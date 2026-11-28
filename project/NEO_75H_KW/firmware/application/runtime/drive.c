#include "drive.h"
#include <math.h>
#include <stddef.h>
#include <string.h>

#define PI 3.14159265358979323846f
#define TAU (2.0f * PI)
#define ADC_RAIL 0.002f
#define ALIGN_HOLD_S 1.0f
#define ALIGN_START_S 1.2f
#define ALIGN_RAMP_S 1.0f
#define ALIGN_SWEEP_S 1.0f

static bool positive(float value) { return isfinite(value) && value > 0.0f; }

static void phase_window_clear(DriveState *s) {
    s->phase_span=0.0f; s->phase_samples=0; s->phase_elapsed_us=0; s->phase_weight=0.0;
    memset(s->phase_square,0,sizeof(s->phase_square));
    memset(s->phase_weighted,0,sizeof(s->phase_weighted));
    memset(s->phase_sum,0,sizeof(s->phase_sum));
}
static void phase_restart(DriveState *s) {
    phase_window_clear(s); s->phase_have_angle=false;
    s->phase_direction=0.0f; s->phase_suspect_us=0; s->phase_candidate=0;
}
static void phase_check(DriveState *s,const float phase[3],float angle,uint32_t elapsed,bool running) {
    if (!s->config.phase_loss_enabled || !running || !isfinite(angle)) {phase_restart(s);return;}
    if (!s->phase_have_angle) {s->phase_previous_angle=angle;s->phase_have_angle=true;return;}
    const float delta=remainderf(angle-s->phase_previous_angle,TAU);
    s->phase_previous_angle=angle;
    if (fabsf(delta)>PI*0.5f || (fabsf(delta)>0.0001f && s->phase_direction*delta<0.0f)) {
        phase_restart(s);return;
    }
    if (fabsf(delta)>0.0001f) s->phase_direction=delta>0.0f?1.0f:-1.0f;
    s->phase_span+=delta;s->phase_elapsed_us+=elapsed;++s->phase_samples;
    const double energy=(double)phase[0]*phase[0]+(double)phase[1]*phase[1]+(double)phase[2]*phase[2];
    const double weight=energy>0.0025 ? (double)fabsf(delta)/energy : 0.0;
    s->phase_weight+=weight;
    for(unsigned i=0;i<3;++i) {
        s->phase_square[i]+=(double)phase[i]*phase[i];
        s->phase_weighted[i]+=weight*(double)phase[i]*phase[i];
        s->phase_sum[i]+=weight*(double)phase[i];
    }
    if(s->phase_elapsed_us>10000000u){phase_restart(s);return;}
    if(fabsf(s->phase_span)<TAU || s->phase_elapsed_us<10000u || s->phase_samples<32u)return;
    double ac[3],rms[3],maximum=0.0,total=0.0;
    for(unsigned i=0;i<3;++i){
        rms[i]=s->phase_square[i]/s->phase_samples;
        ac[i]=s->phase_weight>0.0?fmax(0.0,s->phase_weighted[i]-s->phase_sum[i]*s->phase_sum[i]/s->phase_weight):0.0;
        maximum=fmax(maximum,ac[i]);total+=s->phase_weighted[i];
    }
    uint32_t candidate=0;
    if(total>=0.95*(double)fabsf(s->phase_span)) for(unsigned i=0;i<3;++i){
        const unsigned j=(i+1u)%3u,k=(i+2u)%3u;
        if(rms[j]>=0.25 && rms[k]>=0.25 && ac[i]<0.09*maximum && rms[i]<0.09*fmin(rms[j],rms[k])) candidate|=1u<<i;
    }
    if(candidate && candidate==s->phase_candidate) {
        const uint32_t remaining=s->config.phase_loss_duration_us-s->phase_suspect_us;
        s->phase_suspect_us+=s->phase_elapsed_us<remaining?s->phase_elapsed_us:remaining;
    } else {s->phase_candidate=candidate;s->phase_suspect_us=0;}
    if(candidate && s->phase_suspect_us>=s->config.phase_loss_duration_us) s->phase_loss_active=true;
    phase_window_clear(s);
}
static void off(DriveState *s, DriveOutput *out) {
    out->gate_enabled = false;
    out->duty[0] = out->duty[1] = out->duty[2] = 0.5f;
    current_reset(&s->current);
    s->held_iq_a = 0.0f;
#if ABD_ENABLE_SPEED
    speed_reset(&s->speed);
    s->speed_count = 0; s->speed_dt_s = 0.0f;
#endif
}
static void finish(DriveState *s, DriveOutput *out) {
    out->faults = s->faults | s->policy_faults;
    out->offset_ready = s->offset_count >= s->config.offset_samples;
    out->alignment_ready = s->aligned;
    out->calibrating = s->calibrating;
    out->calibration_progress=0;
    const uint32_t cycles=2u*(uint32_t)s->config.pole_pairs;
    if(s->calibrating || s->calibration_error) {
        const float span=ALIGN_SWEEP_S+ALIGN_HOLD_S;
        const float total=ALIGN_START_S+(float)cycles*span+ALIGN_RAMP_S;
        const float elapsed=ALIGN_START_S+(float)s->calibration_cycles*span+s->calibration_time_s;
        const uint32_t stage=s->calibration_time_s<0?1u:s->calibration_cycles==cycles?4u:
            s->calibration_cycles<(uint32_t)s->config.pole_pairs?2u:3u;
        out->calibration_progress=(s->calibration_error<<24)|((s->calibration_error?6u:stage)<<16)|(uint32_t)fmaxf(0,fminf(999,elapsed/total*1000));
    } else if(s->aligned && s->calibration_cycles==cycles && !out->gate_enabled && !out->faults) {
        out->calibration_progress=(5u<<16)|1000u;
    }
    out->motor_direction = s->encoder_direction;
    out->output_direction = s->output_encoder_direction;
    out->output_direction_ready = s->output_direction_ready;
    s->previous_output = *out;
}
static void trip(DriveState *s, uint32_t faults, DriveOutput *out) {
    s->faults |= faults; s->calibrating = false; off(s, out); finish(s, out);
}
bool drive_init(DriveState *s, const DriveConfig *c) {
    if (s == NULL) return false;
    memset(s, 0, sizeof(*s));
    s->previous_output.duty[0] = s->previous_output.duty[1] = s->previous_output.duty[2] = 0.5f;
    if (c == NULL || !current_validate_config(&c->current) || !positive(c->pole_pairs) || c->pole_pairs > 65535.0f || floorf(c->pole_pairs) != c->pole_pairs ||
        !positive(c->ratio) || !positive(c->calibration_current_a) || c->calibration_current_a > c->current.current_limit_a ||
        !isfinite(c->adc_offset_tolerance) || c->adc_offset_tolerance < 0.0f || c->adc_offset_tolerance >= 0.5f - ADC_RAIL ||
        c->offset_samples == 0 || c->offset_samples > 65536u || c->sample_period_us == 0 || c->sample_period_us > 1000000u ||
        c->current_divider == 0 || c->current_divider > 65536u || c->command_timeout_us == 0 || c->command_timeout_us >= 0x80000000u ||
        !isfinite(c->bus_min_v) || c->bus_min_v < 0.0f || !positive(c->bus_max_v) || c->bus_max_v <= c->bus_min_v ||
        modulation_voltage_limit(&c->modulation, 1.0f) <= 0.0f ||
        (c->angle_source != ANGLE_FORCED && c->angle_source != ANGLE_ENCODER) ||
        (c->phase_loss_enabled && (!c->selected_fault_policies || !c->phase_loss_latched ||
          c->phase_loss_duration_us==0 || c->phase_loss_duration_us>10000000u))) return false;
    for (unsigned i = 0; i < 3; ++i) if (!positive(c->adc_current_scale_a[i])) return false;
    s->config = *c; s->encoder_direction = 1.0f; s->output_encoder_direction = 1.0f;
#if ABD_ENABLE_SPEED
    if (c->speed_divider == 0 || c->speed_divider > 65536u ||
        !observer_init(&s->observer, &c->speed_observer) || !speed_init(&c->speed, &s->speed)) return false;
#endif
    s->configured = true;
    return true;
}
bool drive_set_alignment(DriveState *s, float offset, int direction) {
    if (s == NULL || !s->configured || s->previous_output.gate_enabled || !isfinite(offset) || (direction != 1 && direction != -1)) return false;
    s->electrical_offset_rad = remainderf(offset, TAU);
    s->encoder_direction = (float)direction; s->aligned = true;
    s->output_encoder_direction = 1.0f; s->output_direction_ready = true;
#if ABD_ENABLE_SPEED
    observer_reset(&s->observer);
    s->previous_output.speed_rad_s = 0.0f;
#endif
    return true;
}
void drive_step(DriveState *s, const DriveFrame *f, const DriveCommand *cmd, DriveOutput *out) {
    if (out == NULL) return;
    *out = (DriveOutput){ .duty = {0.5f, 0.5f, 0.5f} };
    if (s == NULL || !s->configured) { out->faults = FAULT_NUMERIC; return; }
    if (f == NULL || cmd == NULL) { trip(s, FAULT_NUMERIC, out); return; }
    *out = s->previous_output;
    const DriveConfig *c = &s->config;
    if (c->selected_fault_policies) {
        uint32_t active = 0u, latched = 0u;
        if (c->bus_protection_enabled && isfinite(f->bus_v) && f->bus_v > c->bus_max_v) active |= FAULT_VOLTAGE;
        if (c->bus_fault_latched) latched |= FAULT_VOLTAGE;
        if (c->current_fault_latched) latched |= FAULT_CURRENT;
        if (c->offset_fault_latched) latched |= FAULT_CURRENT_OFFSET;
        if (c->offset_fault_enabled && s->offset_fault_active) active |= FAULT_CURRENT_OFFSET;
        if (c->phase_loss_latched) latched |= FAULT_PHASE_LOSS;
        if (c->phase_loss_enabled && s->phase_loss_active) active |= FAULT_PHASE_LOSS;
        if (c->electrical_fault_latched) latched |= FAULT_ELECTRICAL_OFFSET;
        if (c->electrical_fault_enabled && c->angle_source==ANGLE_ENCODER &&
            (!s->aligned || !isfinite(s->electrical_offset_rad) ||
             (s->encoder_direction!=1.0f && s->encoder_direction!=-1.0f))) active |= FAULT_ELECTRICAL_OFFSET;
        if (c->phase_current_protection_enabled && s->offset_count >= c->offset_samples) {
            for (unsigned i=0; i<3; ++i) {
                const float current=(f->phase_adc[i]-s->offset[i])*c->adc_current_scale_a[i];
                if (isfinite(current) && fabsf(current)>c->current.current_limit_a) active |= FAULT_CURRENT;
            }
        }
        const bool reset=cmd->reset_fault && !cmd->enable && !cmd->calibrate && !f->hardware_fault;
        if(reset){s->phase_loss_active=false;active&=~(uint32_t)FAULT_PHASE_LOSS;phase_restart(s);}
        s->policy_faults = active | (reset ? 0u : (s->policy_faults & latched));
    }
    if (cmd->reset_fault && !cmd->enable && !cmd->calibrate && !f->hardware_fault) {
        s->faults = 0; s->calibrating = false; s->calibration_error=0; s->have_time = false;
        s->was_enable = s->was_calibrate = false; s->divider_count = 0; s->current_dt_s = 0.0f;
        if (s->offset_count < c->offset_samples) { s->offset_count = 0; memset(s->offset_sum, 0, sizeof(s->offset_sum)); }
#if ABD_ENABLE_SPEED
        observer_reset(&s->observer);
#endif
        off(s, out); finish(s, out); return;
    }
    if (s->faults) { off(s, out); finish(s, out); return; }
    if (f->hardware_fault) { trip(s, FAULT_HARDWARE, out); return; }

    const uint32_t calibration_fault=FAULT_ELECTRICAL_OFFSET;
    const bool alignment_repair=cmd->calibrate && (s->policy_faults & ~calibration_fault)==0u;
    const bool offset_measuring=s->offset_count<c->offset_samples &&
        (s->policy_faults & ~(uint32_t)(FAULT_CURRENT_OFFSET|FAULT_ELECTRICAL_OFFSET))==0u;
    if (s->policy_faults && !offset_measuring && !alignment_repair) {
        s->calibrating=false; s->have_time=false;
        s->divider_count=0; s->current_dt_s=0.0f;
        off(s,out); finish(s,out); return;
    }
    const uint32_t elapsed = s->have_time ? f->now_us - s->previous_us : c->sample_period_us;
    s->previous_us = f->now_us; s->have_time = true;
    if (elapsed == 0 || elapsed >= 0x80000000u || (double)elapsed > 1.5 * (double)c->sample_period_us) { trip(s, FAULT_TIMING, out); return; }
    const float dt = (float)elapsed * 1e-6f;
    if (!positive(f->bus_v) || (!c->selected_fault_policies && c->bus_protection_enabled && (f->bus_v < c->bus_min_v || f->bus_v > c->bus_max_v))) { trip(s, FAULT_VOLTAGE, out); return; }
    for (unsigned i = 0; i < 3; ++i) if (!isfinite(f->phase_adc[i]) || f->phase_adc[i] <= ADC_RAIL || f->phase_adc[i] >= 1.0f - ADC_RAIL) { trip(s, FAULT_ADC, out); return; }
    if (s->offset_count < c->offset_samples) {
        for (unsigned i = 0; i < 3; ++i) s->offset_sum[i] += (double)f->phase_adc[i];
        ++s->offset_count;
        if (s->offset_count == c->offset_samples) {
            bool invalid=false;
            for (unsigned i=0;i<3;++i) {
                s->offset[i]=(float)(s->offset_sum[i]/(double)c->offset_samples);
                invalid=invalid || fabsf(s->offset[i]-0.5f)>c->adc_offset_tolerance;
            }
            if (!c->selected_fault_policies && invalid) {s->offset_count=0;trip(s,FAULT_ADC,out);return;}
            s->offset_fault_active=c->selected_fault_policies && c->offset_fault_enabled && invalid;
            if (s->offset_fault_active) {
                s->policy_faults|=FAULT_CURRENT_OFFSET;
                s->offset_count=0;memset(s->offset_sum,0,sizeof(s->offset_sum));
            } else if (!c->offset_fault_latched) s->policy_faults&=~(uint32_t)FAULT_CURRENT_OFFSET;
        }
        off(s, out); finish(s, out); return;
    }
    float phase[3];
    for (unsigned i = 0; i < 3; ++i) {
        phase[i] = (f->phase_adc[i] - s->offset[i]) * c->adc_current_scale_a[i];
        if (!isfinite(phase[i])) { trip(s, FAULT_NUMERIC, out); return; }
        if (!c->selected_fault_policies && c->phase_current_protection_enabled && fabsf(phase[i]) > c->current.current_limit_a) { trip(s, FAULT_CURRENT, out); return; }
    }
    const float monitor_angle=s->calibrating?s->calibration_angle_rad:
        (c->angle_source==ANGLE_ENCODER?f->motor_angle_rad*c->pole_pairs:cmd->forced_angle_rad);
    phase_check(s,phase,monitor_angle,elapsed,s->previous_output.gate_enabled && (cmd->enable||cmd->calibrate));
    if(s->phase_loss_active){s->policy_faults|=FAULT_PHASE_LOSS;s->calibrating=false;off(s,out);finish(s,out);return;}
    if (cmd->enable || cmd->calibrate) {
        const uint32_t age = f->now_us - cmd->issued_us;
        if (!cmd->valid || age > c->command_timeout_us || age >= 0x80000000u) { trip(s, FAULT_COMMAND, out); return; }
    }
    if (cmd->enable && cmd->calibrate) { trip(s, FAULT_COMMAND, out); return; }
    if (cmd->enable && ((cmd->mode != MODE_CURRENT && cmd->mode != MODE_SPEED) ||
        (cmd->mode == MODE_CURRENT && (!isfinite(cmd->id_a) || !isfinite(cmd->iq_a))) ||
        (cmd->mode == MODE_SPEED && !isfinite(cmd->speed_rad_s)) ||
        (c->angle_source == ANGLE_FORCED && !isfinite(cmd->forced_angle_rad)))) { trip(s, FAULT_NUMERIC, out); return; }
#if !ABD_ENABLE_SPEED
    if (cmd->enable && cmd->mode == MODE_SPEED) { trip(s, FAULT_COMMAND, out); return; }
#endif
    const bool motor_ok = f->motor_valid && isfinite(f->motor_angle_rad);
    if ((cmd->calibrate || (cmd->enable && c->angle_source == ANGLE_ENCODER)) && !motor_ok) { trip(s, FAULT_ENCODER, out); return; }
#if ABD_ENABLE_SPEED
    if (cmd->enable && cmd->mode == MODE_SPEED && c->speed_output_axis &&
        (!f->output_valid || !isfinite(f->output_angle_rad) || !s->output_direction_ready)) { trip(s, FAULT_ENCODER, out); return; }
#endif
    if (!cmd->enable && !cmd->calibrate) { s->calibrating = false; off(s, out); }
    if (cmd->calibrate && !s->was_calibrate) {
        s->calibrating = true; s->aligned = false; s->calibration_time_s = -ALIGN_START_S;
        s->calibration_error=0; s->calibration_cycles=0; s->calibration_sin_sum=0; s->calibration_cos_sum=0; s->calibration_angle_rad=0;
        s->calibration_previous_motor = f->motor_angle_rad; s->calibration_motion = 0.0f;
        s->calibration_start_motor = f->motor_angle_rad;
        s->calibration_previous_output = f->output_angle_rad;
        s->calibration_output_motion = 0.0f;
        s->calibration_output_valid = f->output_valid && isfinite(f->output_angle_rad);
        s->output_direction_ready = false;
        current_reset(&s->current);
    }
    s->was_calibrate = cmd->calibrate;
    if (cmd->enable != s->was_enable || cmd->mode != s->previous_mode) { off(s, out); s->was_enable = cmd->enable; s->previous_mode = cmd->mode; }
    s->current_dt_s += dt;
    if (++s->divider_count < c->current_divider) { finish(s, out); return; }
    s->divider_count = 0;
    const float control_dt = s->current_dt_s; s->current_dt_s = 0.0f;
#if ABD_ENABLE_SPEED
    const bool observer_valid = c->speed_output_axis ? f->output_valid && isfinite(f->output_angle_rad) && s->output_direction_ready : motor_ok;
    const float observer_angle = c->speed_output_axis ? f->output_angle_rad * s->output_encoder_direction : f->motor_angle_rad * s->encoder_direction;
    ObserverOutput speed = observer_update(&s->observer, (ObserverInput){observer_angle, control_dt, observer_valid});
    out->speed_rad_s = speed.valid ? speed.velocity_rad_s / (c->speed_output_axis ? 1.0f : c->ratio) : 0.0f;
#endif
    if (!cmd->enable && !s->calibrating) { finish(s, out); return; }
    float angle = 0.0f, id_ref = 0.0f, iq_ref = 0.0f;
    if (s->calibrating) {
        s->calibration_time_s += control_dt;
        const uint32_t poles=(uint32_t)c->pole_pairs, total=2u*poles;
        const bool reverse=s->calibration_cycles>=poles;
        const float direction=reverse?-1.0f:1.0f;
        const float delta=remainderf(f->motor_angle_rad-s->calibration_previous_motor,TAU);
        s->calibration_previous_motor=f->motor_angle_rad;
        if(s->calibration_time_s>0) s->calibration_motion+=delta;
        s->calibration_output_valid=s->calibration_output_valid && f->output_valid && isfinite(f->output_angle_rad);
        if(s->calibration_output_valid) {
            const float output_delta=remainderf(f->output_angle_rad-s->calibration_previous_output,TAU);
            if(s->calibration_time_s>0) s->calibration_output_motion+=output_delta;
            s->calibration_previous_output=f->output_angle_rad;
        }
        id_ref=c->calibration_current_a;
        if(s->calibration_time_s<0) {

            const float u=fminf(1.0f,(s->calibration_time_s+ALIGN_START_S)/ALIGN_RAMP_S);
            id_ref*=u*u*(3.0f-2.0f); angle=0;
        } else if(s->calibration_cycles==total) {
            const float u=fminf(1.0f,s->calibration_time_s/ALIGN_RAMP_S);
            id_ref*=1.0f-u*u*(3.0f-2.0f); angle=0;
            if(u>=1.0f) {
                s->electrical_offset_rad=(float)atan2(s->calibration_sin_sum,s->calibration_cos_sum);
#if ABD_ENABLE_SPEED
                observer_reset(&s->observer); out->speed_rad_s=0;
#endif
                s->aligned=true;s->calibrating=false;off(s,out);finish(s,out);return;
            }
        } else {

            const float u=fminf(1.0f,s->calibration_time_s/ALIGN_SWEEP_S);
            const float progress=u*u*(3.0f-2.0f);
            angle=(reverse?1.0f-progress:progress)*TAU;
            if(s->calibration_time_s>=ALIGN_SWEEP_S+ALIGN_HOLD_S) {
                const float travel=fabsf(s->calibration_motion)*c->pole_pairs;
                if(!isfinite(travel)||travel<PI||travel>3.0f*PI) {s->calibration_error=1u;trip(s,FAULT_CALIBRATION,out);return;}
                const float motor_direction=s->calibration_motion*direction>0?1.0f:-1.0f;
                if(s->calibration_cycles==0) s->encoder_direction=motor_direction;
                else if(s->encoder_direction!=motor_direction) {s->calibration_error=2u;trip(s,FAULT_CALIBRATION,out);return;}
                const float sample=remainderf(motor_direction*f->motor_angle_rad*c->pole_pairs-angle,TAU);
                if(s->calibration_cycles==0) s->calibration_reference=sample;
                if(fabsf(remainderf(sample-s->calibration_reference,TAU))>PI/6.0f) {s->calibration_error=3u;trip(s,FAULT_CALIBRATION,out);return;}
                s->calibration_sin_sum+=sin((double)sample);s->calibration_cos_sum+=cos((double)sample);
                const float expected_output=fabsf(s->calibration_motion)/c->ratio;
                const float output_travel=fabsf(s->calibration_output_motion);
                const float output_direction=s->calibration_output_motion*direction>0?1.0f:-1.0f;
                const bool output_ok=s->calibration_output_valid && isfinite(output_travel) && output_travel>1e-6f &&
                    output_travel>=expected_output*0.25f && output_travel<=expected_output*4.0f;
                if(s->calibration_cycles==0) {s->output_direction_ready=output_ok;s->output_encoder_direction=output_direction;}
                else s->output_direction_ready=s->output_direction_ready && output_ok && s->output_encoder_direction==output_direction;
#if ABD_ENABLE_SPEED
                if(c->speed_output_axis&&!s->output_direction_ready) {s->calibration_error=4u;trip(s,FAULT_CALIBRATION,out);return;}
#endif
                ++s->calibration_cycles;
                if(s->calibration_cycles==total) {
                    const double length=s->calibration_sin_sum*s->calibration_sin_sum+s->calibration_cos_sum*s->calibration_cos_sum;
                    if(!isfinite((float)length)||length<0.25*(double)total*(double)total) {s->calibration_error=5u;trip(s,FAULT_CALIBRATION,out);return;}
                }
                s->calibration_time_s=0;s->calibration_motion=0;s->calibration_output_motion=0;
            }
        }
        s->calibration_angle_rad=angle;
    } else {
        if (c->angle_source == ANGLE_ENCODER) {
            if (!s->aligned) { off(s, out); finish(s, out); return; }
            angle = remainderf(s->encoder_direction * f->motor_angle_rad * c->pole_pairs - s->electrical_offset_rad, TAU);
        } else angle = cmd->forced_angle_rad;
        if (cmd->mode == MODE_CURRENT) { id_ref = cmd->id_a; iq_ref = cmd->iq_a; }
        else if (cmd->mode == MODE_SPEED) {
#if ABD_ENABLE_SPEED
            if (!speed.valid) { if (out->gate_enabled) trip(s, FAULT_ENCODER, out); else { off(s, out); finish(s, out); } return; }
            s->speed_dt_s += control_dt;
            if (++s->speed_count >= c->speed_divider) {
                if (!speed_step(&c->speed, &s->speed, cmd->speed_rad_s, out->speed_rad_s, s->speed_dt_s, true, &s->held_iq_a)) { trip(s, FAULT_NUMERIC, out); return; }
                s->speed_count = 0; s->speed_dt_s = 0.0f;
            }
            iq_ref = s->held_iq_a;
#else
            trip(s, FAULT_COMMAND, out); return;
#endif
        } else { trip(s, FAULT_COMMAND, out); return; }
    }
    CurrentOutput current;
    if (!current_step(&c->current, &s->current, phase, angle, id_ref, iq_ref,
        modulation_voltage_limit(&c->modulation, f->bus_v), control_dt, &current) ||
        !modulation_step(&c->modulation, current.alpha_v, current.beta_v, f->bus_v, out->duty)) { trip(s, FAULT_NUMERIC, out); return; }
    out->id_a = current.id_a; out->iq_a = current.iq_a; out->gate_enabled = true;
    finish(s, out);
}
