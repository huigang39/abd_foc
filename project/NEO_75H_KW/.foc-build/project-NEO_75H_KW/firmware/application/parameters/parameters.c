#include "parameters.h"
#include <math.h>
#include <string.h>
#include <stdatomic.h>

enum { OK=1, UNSUPPORTED=2, INVALID=3, BUSY=4, CONFLICT=5, STORAGE_ERROR=6, READONLY=7, STALE=8 };
enum { DESCRIBE=1, WRITE=2, SAVE=3, RESTORE=4, DEFAULTS=5, INFO=6, APPLY=7 };
enum { FLOAT32=1, BOOLEAN=2, DISABLED=1 };
static uint32_t bits(float value) { uint32_t v; memcpy(&v, &value, 4); return v; }
static float number(uint32_t v) { float value; memcpy(&value, &v, 4); return value; }
static uint32_t encoded(const ParameterDefinition *d, float v) { return d->type == BOOLEAN ? (v != 0) : bits(v); }
static float decoded(const ParameterDefinition *d, uint32_t v) { return d->type == BOOLEAN ? (float)v : number(v); }
static float value(const DriveConfig *c, uint32_t id) {
    switch (id) {
    case 0x1001: return c->current.kp_d/(6.28318530717958647692f*c->current.inductance_d_h);
    case 0x1002: return c->current.feedforward ? 1 : 0;
    case 0x1003: return c->current.angle_delay_cycles;
    case 0x2001: return c->modulation.duty_max;
#if ABD_ENABLE_SPEED
    case 0x3001: return c->speed_observer.bandwidth_hz;
    case 0x4001: return c->speed.kp;
    case 0x4002: return c->speed.ki;
    case 0x4003: return c->speed.kd;
#endif
    case 0x5001: return c->calibration_current_a;
    default: return NAN;
    }
}
static void assign(DriveConfig *c, uint32_t id, float v) {
    switch (id) {
    case 0x1001:
        c->current.kp_d = 6.28318530717958647692f*v*c->current.inductance_d_h;
        c->current.kp_q = 6.28318530717958647692f*v*c->current.inductance_q_h;
        c->current.ki = 6.28318530717958647692f*v*c->current.resistance_ohm; break;
    case 0x1002: c->current.feedforward = v != 0; break;
    case 0x1003: c->current.angle_delay_cycles = v; break;
    case 0x2001: c->modulation.duty_max = v; break;
#if ABD_ENABLE_SPEED
    case 0x3001: c->speed_observer.bandwidth_hz = v; break;
    case 0x4001: c->speed.kp = v; break;
    case 0x4002: c->speed.ki = v; break;
    case 0x4003: c->speed.kd = v; break;
#endif
    case 0x5001: c->calibration_current_a = v; break;
    default: break;
    }
}
static bool valid(const ParameterDefinition *d, float v) {
    return isfinite(v) && v >= d->minimum && v <= d->maximum &&
           (d->type != BOOLEAN || v == 0 || v == 1);
}
static bool config_valid(const DriveConfig *c) {
    if (!current_validate_config(&c->current)) return false;
#if ABD_ENABLE_SPEED
    ObserverState checked;
    if (!observer_init(&checked, &c->speed_observer)) return false;
#endif
    return true;
}
static void apply(DriveState *drive, const DriveConfig *c) {
    drive->config = *c;
#if ABD_ENABLE_SPEED
    drive->observer.config = c->speed_observer;
    drive->observer.pole_rad_s = 6.28318530717958647692f*c->speed_observer.bandwidth_hz;
#endif
}
static void add(Parameters *s, const DriveConfig *c, uint32_t id, uint32_t type, uint32_t flags,
                const char *group, const char *name, const char *unit, float lo, float hi) {
    s->definitions[s->count++] = (ParameterDefinition){id,type,flags,name,group,unit,lo,hi,value(c,id)};
}
void parameters_init(Parameters *s, DriveState *drive, const DriveConfig *limits, ParameterStorage io, uint32_t boot) {
    memset(s, 0, sizeof(*s)); s->boot = boot; s->revision = 1; s->saved_revision = 1; s->save_client = -1;
    const float current_nyquist = 500000.0f/((float)limits->sample_period_us*limits->current_divider);
    add(s, limits, 0x1001, FLOAT32, 0, "电流环", "带宽", "Hz", 0.001f, nextafterf(current_nyquist, 0));
    add(s, limits, 0x1002, BOOLEAN, DISABLED, "电流环", "前馈", "", 0, 1);
    add(s, limits, 0x1003, FLOAT32, DISABLED, "补偿器", "角度延迟补偿", "cycle", 0, 100);
    add(s, limits, 0x2001, FLOAT32, 0, "调制", "最大占空比", "", nextafterf(limits->modulation.duty_min, 1), limits->modulation.duty_max);
#if ABD_ENABLE_SPEED
    add(s, limits, 0x3001, FLOAT32, DISABLED, "观测器", "带宽", "Hz", 0.001f, nextafterf(500000.0f/limits->task_period_us[TASK_CONTROL], 0));
    add(s, limits, 0x4001, FLOAT32, 0, "速度环", "Kp", "", 0, 1000);
    add(s, limits, 0x4002, FLOAT32, 0, "速度环", "Ki", "", 0, 1000);
    add(s, limits, 0x4003, FLOAT32, 0, "速度环", "Kd", "", 0, 1000);
#endif
    if (limits->calibration_enabled)
        add(s, limits, 0x5001, FLOAT32, DISABLED, "校准", "电流", "A", 0.001f, limits->current.current_limit_a);
    parameter_store_init(&s->store, io);
    DriveConfig candidate = *limits;
    for (unsigned i = 0; i < s->count; ++i) {
        const ParameterDefinition *d = &s->definitions[i];
        const uint8_t *r = parameter_record(s->store.data, s->store.length, d->id, 0);
        float v = d->default_value;
        if (r) {
            if (parameter_u32(r+8) == 0 && parameter_u32(r+12) == 0) {
                /* Explicit default tombstone, including after downgrade. */
            } else if (parameter_u32(r+8) == d->type && parameter_u32(r+12) == 4 && valid(d, decoded(d, parameter_u32(r+24)))) {
                v = decoded(d, parameter_u32(r+24));
                assign(&candidate,d->id,v);
            } else s->rejected |= 1u << i;
        }
        s->saved[i] = v; s->values[i]=v;
    }
    if (config_valid(&candidate)) apply(drive, &candidate);
    else {
        s->rejected = (1u << s->count)-1;
        for (unsigned i=0; i<s->count; ++i) s->values[i]=s->saved[i]=s->definitions[i].default_value;
    }
    for (unsigned i=0; i<s->count; ++i) {
        s->observed[i]=value(&drive->config,s->definitions[i].id);
    }
}
void parameters_mailbox_init(Parameters *s, volatile ParameterMailbox *m) {
    memset((void *)m, 0, sizeof(*m)); m->version = 1; m->boot = s->boot; m->size = sizeof(*m);
    atomic_thread_fence(memory_order_release); m->magic = PARAMETER_MAGIC;
}
bool parameters_saving(const Parameters *s) { return s->save_client >= 0; }
static bool dirty(const Parameters *s) {
    for (unsigned i=0; i<s->count; ++i)
        if (s->edited[i] || s->values[i] != s->saved[i]) return true;
    return false;
}
static void respond(Parameters *s, DriveState *drive, volatile ParameterMailbox *m, unsigned client, uint32_t status) {
    (void)drive;
    uint32_t r[64] = {0};
    const uint32_t *q = s->requests[client];
    r[0]=q[0]; r[1]=status; r[2]=s->boot; r[3]=s->revision; r[4]=s->saved_revision; r[5]=s->count;
    r[6]=(s->store.available ? 1u : 0u) | (s->store.readonly ? 2u : 0u) |
         (dirty(s) ? 4u : 0u) | (s->rejected ? 8u : 0u);
    r[44]=q[1]; r[45]=q[15];
    if (q[2] == DESCRIBE && q[3] < s->count) {
        const unsigned i=q[3]; const ParameterDefinition *d=&s->definitions[i];
        r[7]=d->id; r[8]=0; r[9]=d->type; r[10]=d->flags;
        r[11]=encoded(d,s->values[i]); r[12]=encoded(d,s->saved[i]);
        r[13]=encoded(d,d->default_value); r[14]=bits(d->minimum); r[15]=bits(d->maximum);
        memcpy((uint8_t *)r+64,d->group,strlen(d->group));
        memcpy((uint8_t *)r+96,d->name,strlen(d->name));
        memcpy((uint8_t *)r+160,d->unit,strlen(d->unit));
    }
    r[63]=parameter_crc(r,252);
    m->response[0]=0; atomic_thread_fence(memory_order_release);
    for (unsigned i=1; i<64; ++i) m->response[i]=r[i];
    atomic_thread_fence(memory_order_release); m->response[0]=r[0];
    s->sequence[client]=q[0];
}
void parameters_service(Parameters *s, DriveState *drive, const DriveConfig *limits,
                        volatile ParameterMailbox *m, unsigned client, uint32_t owner, uint32_t applied_revision, bool authorized, bool disabled) {
    if (client > 1) return;
    bool changed=false;
    for (unsigned i=0; i<s->count; ++i) {
        const float current=value(&drive->config,s->definitions[i].id);
        if (current != s->observed[i]) { s->values[i]=s->observed[i]=current; s->edited[i]=true; s->reset_to_default[i]=false; changed=true; }
    }
    if (changed && s->revision < UINT32_MAX) s->revision++;
    if (s->save_client == (int)client) {
        const int result = parameter_store_poll(&s->store);
        if (!result) return;
        if (result > 0) {
            s->saved_revision=s->revision;
            for (unsigned i=0; i<s->count; ++i) { s->saved[i]=s->values[i]; s->edited[i]=false; s->reset_to_default[i]=false; }
        }
        s->save_client=-1; respond(s,drive,m,client,result > 0 ? OK : STORAGE_ERROR); return;
    }
    /* A RAM change made after the previous publication is acknowledged only now,
       after main has published the complete next DriveSetpoint. */
    if (s->requests[client][0] && s->requests[client][0] != s->sequence[client]) {
        if (applied_revision != s->revision) return;
        respond(s,drive,m,client,OK); return;
    }
    uint32_t q[16]; for (unsigned i=0; i<16; ++i) q[i]=m->request[i];
    atomic_thread_fence(memory_order_acquire);
    if (!q[0] || (q[0] == s->sequence[client] && q[1] == s->requests[client][1]) ||
        q[0] != m->request[0] || parameter_crc(q,60) != q[15]) return;
    memcpy(s->requests[client],q,sizeof(q));
    uint32_t status=OK;
    if (q[8] != s->boot || !authorized || q[1] != owner) status=STALE;
    else if (q[2] == DESCRIBE) { if (q[3] >= s->count) status=INVALID; }
    else if (q[2] == INFO) {}
    else if (parameters_saving(s) || drive->calibrating) status=BUSY;
    else if (q[7] != s->revision || s->revision == UINT32_MAX) status=CONFLICT;
    else if (q[2] == SAVE) {
        if (!disabled) status=BUSY;
        else if (!s->store.available) status=UNSUPPORTED;
        else if (s->store.readonly) status=READONLY;
        else {
            memcpy(s->buffer,s->store.data,s->store.length); uint32_t length=s->store.length;
            for (unsigned i=0; i<s->count; ++i) {
                const ParameterDefinition *d=&s->definitions[i]; const float v=s->values[i];
                /* Preserve a rejected/unknown representation unless this field was explicitly edited. */
                if (!s->edited[i] && ((s->rejected & (1u << i)) || v == s->saved[i])) continue;
                uint8_t bytes[4]; parameter_put32(bytes,encoded(d,v));
                if (!parameter_record_set(s->buffer,&length,d->id,0,s->reset_to_default[i] ? 0 : (uint16_t)d->type,
                    bytes,s->reset_to_default[i] ? 0 : 4,s->store.generation+1)) status=STORAGE_ERROR;
            }
            if (status == OK) {
                if (!parameter_store_begin(&s->store,s->buffer,length)) status=STORAGE_ERROR;
                else { s->save_client=(int)client; return; }
            }
        }
    } else if (q[2] == APPLY) {
        uint32_t batch[44];
        for (unsigned i=0; i<44; ++i) batch[i]=m->reserved[i];
        atomic_thread_fence(memory_order_acquire);
        DriveConfig candidate=drive->config;
        float next_values[PARAMETER_MAX]; memcpy(next_values,s->values,sizeof(next_values));
        uint32_t selected=0;
        if (!q[3] || q[3]>11 || q[3]>s->count || parameter_crc(batch,q[3]*16)!=q[4]) status=INVALID;
        for (unsigned n=0; n<q[3] && status==OK; ++n) {
            const uint32_t *item=batch+n*4;
            unsigned i=0;
            while (i<s->count && s->definitions[i].id!=item[0]) ++i;
            if (i==s->count || item[1]!=0 || (selected & (1u<<i))) { status=INVALID; break; }
            const ParameterDefinition *d=&s->definitions[i];
            const float v=decoded(d,item[3]);
            if (item[2]!=d->type || !valid(d,v)) status=INVALID;
            else if ((d->flags & DISABLED) && !disabled) status=BUSY;
            else { selected|=1u<<i; next_values[i]=v; assign(&candidate,d->id,v); }
        }
        if (status==OK && !config_valid(&candidate)) status=INVALID;
        if (status==OK) {
            apply(drive,&candidate); s->revision++;
            memcpy(s->values,next_values,sizeof(s->values));
            for (unsigned i=0; i<s->count; ++i) {
                s->observed[i]=value(&candidate,s->definitions[i].id);
                if (selected & (1u<<i)) { s->edited[i]=true; s->reset_to_default[i]=false; }
            }
            s->rejected &= ~selected;
            return;
        }
    } else if (q[2] == WRITE || q[2] == RESTORE || q[2] == DEFAULTS) {
        DriveConfig candidate=q[2] == WRITE ? drive->config : *limits; int selected=-1;
        float next_values[PARAMETER_MAX]; memcpy(next_values,s->values,sizeof(next_values));
        if (q[2] != WRITE && !disabled) status=BUSY;
        for (unsigned i=0; i<s->count && status==OK; ++i) {
            const ParameterDefinition *d=&s->definitions[i];
            if (q[2] == WRITE && (q[3] != d->id || q[4] != 0)) continue;
            const float v=q[2] == WRITE ? decoded(d,q[6]) : q[2] == RESTORE ? s->saved[i] : d->default_value;
            next_values[i]=v;
            selected=(int)i;
            if (q[2] == WRITE && q[5] != d->type) status=INVALID;
            else if ((d->flags & DISABLED) && !disabled) status=BUSY;
            else if (!valid(d,v)) status=INVALID;
            else if (q[2] == WRITE) assign(&candidate,d->id,v);
            else if (q[2] == RESTORE) {
                const uint8_t *r=parameter_record(s->store.data,s->store.length,d->id,0);
                if (r && parameter_u32(r+8)==d->type && !(s->rejected & (1u << i))) assign(&candidate,d->id,v);
            }
        }
        if (selected < 0 || !config_valid(&candidate)) status=INVALID;
        if (status==OK) {
            apply(drive,&candidate); s->revision++;
            memcpy(s->values,next_values,sizeof(s->values));
            for (unsigned i=0; i<s->count; ++i) s->observed[i]=value(&candidate,s->definitions[i].id);
            if (q[2] == WRITE) { s->edited[selected]=true; s->reset_to_default[selected]=false; s->rejected &= ~(1u << selected); }
            else for (unsigned i=0; i<s->count; ++i) {
                s->edited[i]=(q[2] == DEFAULTS); s->reset_to_default[i]=(q[2] == DEFAULTS);
            }
            if (q[2] == DEFAULTS) s->rejected=0;
            return;
        }
    } else status=UNSUPPORTED;
    respond(s,drive,m,client,status);
}
