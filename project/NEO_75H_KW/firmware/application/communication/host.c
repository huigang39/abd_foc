#include "host.h"
#include <math.h>
#include <stddef.h>
#include <stdatomic.h>
#include <string.h>

_Static_assert(sizeof(HostMailbox) == 224, "host mailbox size");
_Static_assert(offsetof(HostMailbox, publication) == 100, "host publication offset");
_Static_assert(offsetof(HostMailbox, feedback) == 124, "host feedback offset");
static bool next_commit(uint32_t next, uint32_t previous) {
    const uint32_t delta = next - previous;
    return next != 0u && (next & 1u) == 0u && delta != 0u && delta < 0x80000000u;
}
static bool mode_supported(int8_t mode) {
    return mode == -10
#if ABD_ENABLE_SPEED
        || mode == 9
#endif
        ;
}
static float finite_or_zero(float value) { return isfinite(value) ? value : 0.0f; }
static float mechanical_angle(float value, float direction) {
    if (!isfinite(value)) return 0.0f;
    const float tau = 6.28318530717958647692f;
    const float angle = fmodf(value * direction, tau);
    return angle < 0.0f ? angle + tau : angle;
}
void host_init(HostState *s, volatile HostMailbox *m) {
    memset(s, 0, sizeof(*s));
    const HostMailbox empty = {0};
    *m = empty;
    s->statusword = 0x40u; s->mode = -10;
    m->version = 2; m->size = sizeof(*m);
    atomic_thread_fence(memory_order_seq_cst);
    m->magic = 0x4a4c4e4bu;
}
static void accept(HostState *s, volatile HostMailbox *m, uint32_t now,
    const DriveConfig *c, const DriveOutput *previous) {
    const uint32_t commit = m->commit;
    if (!next_commit(commit, s->last_commit)) return;
    const uint32_t session = m->session, lease = m->lease_us, request = m->request;
    const uint16_t word = m->controlword;
    const int8_t mode = m->mode;
    const uint8_t flags = m->flags;
    float values[15];
    for (unsigned i = 0; i < 15; ++i) values[i] = m->values[i];
    atomic_thread_fence(memory_order_seq_cst);
    if (commit != m->commit) return;
    s->last_commit = commit;
    s->accepted_session = session;
    if (request == 0u && (s->owner == 0u || session == s->owner)) {
        s->owner = 0u; s->enable_requested = false; s->calibration_requested = false;
        s->statusword = previous->faults ? 8u : 0x40u; s->feedback_status = 0; s->feedback_source = 0;
        return;
    }
    bool valid = session != 0u && request == 1u && lease >= 20000u && lease <= 100000u &&
        mode_supported(mode) && (flags & ~67u) == 0u;
    for (unsigned i = 0; i < 15; ++i) valid = valid && isfinite(values[i]);
    valid = valid && fabsf(values[3]) <= c->current.current_limit_a;
#if ABD_ENABLE_SPEED
    valid = valid && fabsf(values[1]) <= c->speed.speed_limit_rad_s;
#endif
    if (s->owner != 0u && s->owner != session) valid = false;
    if (s->owner == 0u && (word != 0u || flags != 0u)) valid = false;
    if (!valid) {
        s->command_bad = true; s->feedback_status = 3; s->feedback_source = 0;
        return;
    }
    if (!s->owner) { s->parameter_request=0;s->parameter_sequence=0;s->parameter_status=0; s->enable_requested=false; s->calibration_requested=false; s->previous_flags=0; }
    s->owner = session; s->lease_us = lease; s->last_command_us = now;
    s->timed_out = false; s->command_bad = false;
    s->feedback_status = 1; s->feedback_source = 2;
    s->mode = mode; s->iq_a = values[3]; s->speed_rad_s = values[1];
    if ((flags & 64u) && !(flags & 3u) && !(word & 0x80u) && values[4] >= 1.0f && values[4] <= 16777215.0f &&
        floorf(values[4]) == values[4] && (values[5] == 1.0f || values[5] == 2.0f) &&
        values[6] >= 1.0f && values[6] <= 5.0f && floorf(values[6]) == values[6]) {
        s->parameter_request=(uint32_t)values[4];
        s->parameter_operation=(uint32_t)values[5];s->parameter_group=(uint32_t)values[6];
        for(unsigned i=0;i<8;i++)s->parameter_input[i]=values[7+i];
    }
    if ((flags & 2u) != 0u) {
        s->calibration_requested = false; s->enable_requested = false;
        s->statusword = previous->faults ? 8u : 0x40u;
    } else if ((word & 0x80u) != 0u) {
        s->reset_pending = true; s->calibration_requested = false;
        s->enable_requested = false; s->statusword = 0x40u;
    } else if (previous->faults != 0u) {
        s->statusword = 8u; s->enable_requested = false;

        if(previous->faults==FAULT_ELECTRICAL_OFFSET && (flags&1u)!=0u &&
           (s->previous_flags&1u)==0u && previous->offset_ready) {
            s->calibration_requested=true;s->calibration_started=false;
        }
    } else {
        const uint16_t control = word & 0x8fu;
        if (control == 6u) { s->statusword = 0x21u; s->enable_requested = false; }
        else if (control == 7u && (s->statusword == 0x21u || s->statusword == 0x23u || s->statusword == 0x27u)) {
            s->statusword = 0x23u; s->enable_requested = false;
        } else if (control == 15u && (s->statusword == 0x23u || s->statusword == 0x27u)) {
            s->enable_requested = previous->offset_ready && previous->alignment_ready && !s->calibration_requested;
            s->statusword = s->enable_requested ? 0x27u : 0x23u;
        } else { s->statusword = 0x40u; s->enable_requested = false; }
        if ((flags & 1u) != 0u && (s->previous_flags & 1u) == 0u && !s->enable_requested && previous->offset_ready) {
            s->calibration_requested = true; s->calibration_started = false;
        }
    }
    s->previous_flags = flags;
}
DriveCommand host_command(HostState *s, volatile HostMailbox *m,
    uint32_t now, const DriveConfig *c, const DriveOutput *previous) {
    accept(s, m, now, c, previous);

    if (previous->faults) {
        s->statusword=8u; s->enable_requested=false;
    } else if (s->statusword == 8u) {
        s->statusword=0x40u; s->enable_requested=false;
    }
    if (s->owner != 0u && now - s->last_command_us > s->lease_us) {
        s->timed_out = true; s->owner = 0; s->feedback_status = 4; s->feedback_source = 0;
    }
    if (s->calibration_requested && previous->calibrating) s->calibration_started = true;
    if ((previous->faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET) || (s->calibration_started && !previous->calibrating)) s->calibration_requested = false;
    const bool live = s->owner != 0u && !s->timed_out && !s->command_bad;

    DriveCommand command = { .valid = live, .enable = s->enable_requested,
        .calibrate = s->calibration_requested, .reset_fault = live && s->reset_pending,
        .mode = s->mode == 9 ? MODE_SPEED : MODE_CURRENT,
        .iq_a = s->iq_a, .speed_rad_s = s->speed_rad_s, .issued_us = now };
    s->reset_pending = false;
    if (previous->faults) { command.enable = false;
        if(previous->faults!=FAULT_ELECTRICAL_OFFSET)command.calibrate = false;
    }
    return command;
}

static void reject_busy(HostState *s, volatile HostMailbox *m) {
    const uint32_t commit=m->commit, session=m->session;
    atomic_thread_fence(memory_order_seq_cst);
    if (commit!=m->commit || !next_commit(commit,s->last_commit)) return;
    s->last_commit=commit; s->accepted_session=session;
    s->feedback_status=3; s->feedback_source=0;
}
DriveCommand host_dual_command(HostState *a, volatile HostMailbox *ma,
    HostState *b, volatile HostMailbox *mb, uint32_t now,
    const DriveConfig *config, const DriveOutput *previous) {
    if (a->owner) {
        reject_busy(b,mb);
        return host_command(a,ma,now,config,previous);
    }
    if (b->owner) {
        reject_busy(a,ma);
        return host_command(b,mb,now,config,previous);
    }
    if (previous->gate_enabled || previous->calibrating) {
        reject_busy(a,ma); reject_busy(b,mb);
        return (DriveCommand){0};
    }
    DriveCommand command=host_command(a,ma,now,config,previous);
    if (a->owner) { reject_busy(b,mb); return command; }
    return host_command(b,mb,now,config,previous);
}
void host_feedback(HostState *s, volatile HostMailbox *m,
    const DriveFrame *f, const DriveConfig *c, const DriveOutput *out) {
    HostFeedback feedback = {0};
    const bool motor_valid = f->motor_valid && isfinite(f->motor_angle_rad);
    const bool output_valid = f->output_valid && isfinite(f->output_angle_rad) && out->output_direction_ready;
    feedback.statusword = out->faults ? 8u : s->statusword;
    feedback.mode = s->mode;
    feedback.valid = (uint8_t)((motor_valid ? 1u : 0u) | (output_valid ? 2u : 0u) |
        (f->load_torque_valid && isfinite(f->load_torque_nm) ? 4u : 0u) |
        (out->alignment_ready && out->offset_ready ? 8u : 0u) | (out->calibrating ? 16u : 0u) |
        (f->inverter_temperature_valid && isfinite(f->inverter_temperature_c) ? 32u : 0u) |
        (f->motor_temperature_valid && isfinite(f->motor_temperature_c) ? 64u : 0u));
    feedback.faults = out->faults;
    feedback.calibration_progress = out->calibration_progress;
    feedback.parameter_sequence=s->parameter_sequence;feedback.parameter_status=s->parameter_status;
    for(unsigned i=0;i<8;i++)feedback.parameter_values[i]=s->parameter_values[i];
    const bool changed = s->last_commit != m->accepted_commit || s->accepted_session != m->accepted_session ||
        s->feedback_status != m->status || s->feedback_source != m->source ||
        feedback.parameter_sequence != m->feedback.parameter_sequence ||
        feedback.statusword != m->feedback.statusword || feedback.mode != m->feedback.mode ||
        feedback.faults != m->feedback.faults || ((feedback.valid ^ m->feedback.valid) & 24u) != 0u;
    if (s->feedback_published && !changed && (uint32_t)(f->now_us - s->feedback_us) < 5000u) return;
    feedback.sequence = ++s->feedback_sequence; feedback.sample_us = f->now_us;
    feedback.motor_position = mechanical_angle(f->motor_angle_rad, out->motor_direction);
    feedback.motor_velocity = finite_or_zero(out->speed_rad_s * c->ratio);
    feedback.position = output_valid ? mechanical_angle(f->output_angle_rad, out->output_direction) : feedback.motor_position / c->ratio;
    feedback.velocity = finite_or_zero(out->speed_rad_s); feedback.iq = finite_or_zero(out->iq_a);
    feedback.load_torque = f->load_torque_valid ? finite_or_zero(f->load_torque_nm) : 0.0f;
    feedback.bus_voltage = finite_or_zero(f->bus_v);
    feedback.inverter_temperature=finite_or_zero(f->inverter_temperature_c);
    feedback.motor_temperature=finite_or_zero(f->motor_temperature_c);
    const uint32_t publication = m->publication & ~1u;
    m->publication = publication + 1u;
    atomic_thread_fence(memory_order_seq_cst);
    m->status = s->feedback_status; m->source = s->feedback_source;
    m->accepted_commit = s->last_commit; m->accepted_session = s->accepted_session;
    m->feedback = feedback;
    atomic_thread_fence(memory_order_seq_cst);
    m->publication = publication + 2u;
    s->feedback_us = f->now_us; s->feedback_published = true;
}

void host_parameters(HostState *s, DriveState *drive, const DriveConfig *limits) {
    if (!s || !drive || !limits || !drive->configured || !s->owner || s->timed_out || s->command_bad ||
        !s->parameter_request || s->parameter_request==s->parameter_sequence) return;
    const bool write=s->parameter_operation==2u;
    DriveConfig c=drive->config;
    const float *v=s->parameter_input;
    uint32_t status=1u;
    for(unsigned i=0;i<8;i++)s->parameter_values[i]=0.0f;
    if(write && (drive->calibrating || s->calibration_requested || s->reset_pending))status=4u;
    if(status==1u)switch(s->parameter_group) {
    case 1: {
        if(!isfinite(c.current.inductance_d_h) || c.current.inductance_d_h<=0.0f){status=3u;break;}
        if(write) {
            const float hz=1000000.0f/((float)c.sample_period_us*(float)c.current_divider);
            if(!isfinite(v[0]) || v[0]<=0.0f || v[0]>=hz*0.5f ||
               (v[1]!=0.0f && v[1]!=1.0f) || !isfinite(v[2]) || v[2]<0.0f || v[2]>100.0f) {status=3u;break;}
            const float omega=6.28318530717958647692f*v[0];
            c.current.kp_d=omega*c.current.inductance_d_h;c.current.kp_q=omega*c.current.inductance_q_h;
            c.current.ki=omega*c.current.resistance_ohm;c.current.feedforward=v[1]==1.0f;c.current.angle_delay_cycles=v[2];
            if(!current_validate_config(&c.current)) {status=3u;break;}
        }
        s->parameter_values[0]=c.current.kp_d/(6.28318530717958647692f*c.current.inductance_d_h);
        s->parameter_values[1]=c.current.feedforward?1.0f:0.0f;s->parameter_values[2]=c.current.angle_delay_cycles;
        break;
    }
    case 2:
        if(write) {
            if(!isfinite(v[0]) || v[0]<=c.modulation.duty_min || v[0]>limits->modulation.duty_max){status=3u;break;}
            c.modulation.duty_max=v[0];
        }
        s->parameter_values[0]=c.modulation.duty_max;break;
#if ABD_ENABLE_SPEED
    case 3:
        if(write) {
            const float hz=1000000.0f/(float)c.sample_period_us;
            ObserverState checked;
            if(!isfinite(v[0]) || v[0]<=0.0f || v[0]>=hz*0.5f){status=3u;break;}
            c.speed_observer.bandwidth_hz=v[0];
            if(!observer_init(&checked,&c.speed_observer)){status=3u;break;}
        }
        s->parameter_values[0]=c.speed_observer.bandwidth_hz;break;
    case 4:
        if(write) {
            for(unsigned i=0;i<3;i++)if(!isfinite(v[i]) || v[i]<0.0f || v[i]>1000.0f)status=3u;
            if(status!=1u)break;
            c.speed.kp=v[0];c.speed.ki=v[1];c.speed.kd=v[2];
        }
        s->parameter_values[0]=c.speed.kp;s->parameter_values[1]=c.speed.ki;s->parameter_values[2]=c.speed.kd;break;
#endif
    case 5:
        if(write) {
            if(!isfinite(v[0]) || v[0]<=0.0f || v[0]>limits->current.current_limit_a){status=3u;break;}
            c.calibration_current_a=v[0];
        }
        s->parameter_values[0]=c.calibration_current_a;break;
    default: status=2u;break;
    }
    if(status==1u && write) {
        drive->config=c;
#if ABD_ENABLE_SPEED
        if(s->parameter_group==3u) {
            drive->observer.config=c.speed_observer;
            drive->observer.pole_rad_s=6.28318530717958647692f*c.speed_observer.bandwidth_hz;
        }
#endif
    }

    s->parameter_status=status;s->parameter_sequence=s->parameter_request;
}
