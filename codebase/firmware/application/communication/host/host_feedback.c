#include "host.h"
#include "actuator.h"
#include <math.h>
#include <stdatomic.h>
#include <string.h>

static uint32_t host_capabilities(const DriveConfig *config) {
    uint32_t capabilities = HOST_CAPABILITIES_V1 | HOST_CAPABILITY_PARAMETERS;
    if (config->supported_modes & 1u)
        capabilities |= HOST_CAPABILITY_CST;
    if (config->torque_calibration.count)
        capabilities |= HOST_CAPABILITY_TORQUE_UNITS;
#include "composition/host_feedback_motion_capabilities.inc"
#include "composition/host_feedback_backup_capability.inc"
    if (config->calibration_enabled)
        capabilities |= HOST_CAPABILITY_ELECTRICAL_ZERO;
    if (config->encoder_calibration_enabled)
        capabilities |= HOST_CAPABILITY_GW_CALIBRATION;
    if (config->torque.zero_enabled)
        capabilities |= HOST_CAPABILITY_TORQUE_ZERO;
    if (config->torque_ripple_identification_enabled)
        capabilities |= HOST_CAPABILITY_TORQUE_RIPPLE;
    if (config->friction_identification_enabled)
        capabilities |= HOST_CAPABILITY_FRICTION;
    if (config->output_zero_enabled)
        capabilities |= HOST_CAPABILITY_OUTPUT_ZERO;
    if (config->fault_enabled_mask & FAULT_MOTOR_TEMPERATURE)
        capabilities |= HOST_CAPABILITY_MOTOR_TEMPERATURE;
    if (config->fault_enabled_mask & FAULT_INVERTER_TEMPERATURE)
        capabilities |= HOST_CAPABILITY_INVERTER_TEMPERATURE;
    if (config->supported_modes & ~7u) {
        capabilities = (capabilities & 0xffffu) | HOST_CAPABILITIES_V2;
        for (unsigned mode = CONTROL_MODE_PP; mode < CONTROL_MODE_COUNT; ++mode) {
#include "composition/host_feedback_mode_capabilities.inc"
            if (config->supported_modes & CONTROL_MODE_BIT(mode))
                capabilities |= 1u << (mode + 11u);
        }
    }
    if (config->torque_ripple_identification_enabled) {
        capabilities &= (capabilities & 0xffff0000u) == HOST_CAPABILITIES_V1 ? 0xffffu : 0xffffffu;
        capabilities |= HOST_CAPABILITIES_V4;
    }
#include "composition/host_feedback_sound.inc"
    if (config->sensorless.source && (config->fault_enabled_mask & FAULT_SENSORLESS_CONTROL))
        capabilities =
            (capabilities & 0xffffffu) | HOST_CAPABILITIES_V5 | HOST_CAPABILITY_SENSORLESS;
    return capabilities;
}

static float finite_or_zero(float value) {
    return isfinite(value) ? value : 0.0f;
}

void host_storage_begin(volatile HostMailbox *mailbox) {
    const uint32_t publication = mailbox->publication & ~1u;
    mailbox->publication = publication + 1u;
    atomic_thread_fence(memory_order_seq_cst);
    mailbox->status = HOST_STATUS_STORAGE_BUSY;
    if (mailbox->version >= 4u)
        mailbox->reserved_out = host_feedback_checksum(mailbox);
    atomic_thread_fence(memory_order_seq_cst);
    mailbox->publication = publication + 2u;
}

void host_feedback(HostState *host_state,
                   volatile HostMailbox *mailbox,
                   const DriveFrame *sample_frame,
                   const DriveConfig *drive_config,
                   const DriveOutput *out) {
    HostFeedback feedback = {0};
    const bool motor_valid = out->motor_position_valid;
    const bool output_valid = out->output_position_valid;
    const bool temperature_ready =
        (!(drive_config->fault_enabled_mask & FAULT_MOTOR_TEMPERATURE) ||
         (sample_frame->motor_temperature_valid && isfinite(sample_frame->motor_temperature_c))) &&
        (!(drive_config->fault_enabled_mask & FAULT_INVERTER_TEMPERATURE) ||
         (sample_frame->inverter_temperature_valid &&
          isfinite(sample_frame->inverter_temperature_c)));
    ControlMode mode = CONTROL_MODE_CST;
    (void)control_mode_decode(host_state->mode, &mode);
    const bool bypass_offset = out->calibrating || out->sensorless ||
                               control_mode_is_open_loop(mode) || mode == CONTROL_MODE_HM;
    uint32_t canonical_faults[FAULT_WORD_COUNT];
    for (unsigned i = 0u; i < FAULT_WORD_COUNT; ++i)
        canonical_faults[i] = out->fault_words[i];
    if (bypass_offset)
        fault_words_clear_slot(canonical_faults, FAULT_SLOT_ELECTRICAL_OFFSET);
    const bool any_fault = fault_words_any(canonical_faults);
    if (any_fault || host_state->statusword != 0x27u)
        host_state->operation_started = false;
    else if (temperature_ready && (out->gate_enabled || mode == CONTROL_MODE_HM))
        host_state->operation_started = true;
    feedback.statusword = any_fault ? 8u
                          : host_state->statusword == 0x27u && !host_state->operation_started
                              ? 0x23u
                              : host_state->statusword;
    if (!any_fault && (host_state->statusword == 0x27u || mode == CONTROL_MODE_HM))
        feedback.statusword |= out->mode_status;

    if (out->warnings & drive_config->fault_enabled_mask & FAULT_MOTOR_TEMPERATURE)
        feedback.statusword |= 0x4080u;
    if (out->warnings & drive_config->fault_enabled_mask & FAULT_INVERTER_TEMPERATURE)
        feedback.statusword |= 0x8080u;
    feedback.mode = host_state->mode;
    feedback.valid =
        (uint8_t)((motor_valid ? 1u : 0u) | (output_valid || out->position_valid ? 2u : 0u) |
                  (sample_frame->load_torque_valid && isfinite(sample_frame->load_torque_nm) ? 4u
                                                                                             : 0u) |
                  ((out->alignment_ready || out->sensorless || control_mode_is_open_loop(mode) ||
                    mode == CONTROL_MODE_HM) &&
                           out->offset_ready
                       ? 8u
                       : 0u) |
                  (out->calibrating ? 16u : 0u) |
                  (sample_frame->inverter_temperature_valid &&
                           isfinite(sample_frame->inverter_temperature_c)
                       ? 32u
                       : 0u) |
                  (sample_frame->motor_temperature_valid &&
                           isfinite(sample_frame->motor_temperature_c)
                       ? 64u
                       : 0u));
    uint32_t wire_faults[FAULT_WORD_COUNT];
    fault_words_encode(canonical_faults, drive_config->fault_word_bits, wire_faults);
    feedback.faults = wire_faults[0];
    feedback.calibration_progress = out->calibration_progress & 0x00ffffffu;
    feedback.error_code = fault_error_code_mapped(
        canonical_faults, drive_config->fault_error_codes, drive_config->fault_word_bits);
    if (!feedback.error_code && !fault_words_any(out->fault_words))
        feedback.error_code = out->error_code;
    feedback.parameter_sequence = host_state->parameter_sequence;
    feedback.parameter_status = (uint16_t)host_state->parameter_status;
    for (unsigned i = 0; i < 8; i++)
        feedback.parameter_values[i] = host_state->parameter_values[i];
    if (!host_state->parameter_sequence) {
        for (unsigned i = 0u; i < 4u; ++i)
            memcpy(&feedback.parameter_values[i], &wire_faults[i + 1u], sizeof(uint32_t));
        feedback.parameter_values[6] = (float)(host_state->completed_calibrations & 0xffffu);
        feedback.parameter_values[7] = finite_or_zero(out->id_a);
    }
    feedback.sequence = ++host_state->feedback_sequence;
    feedback.sample_us = sample_frame->now_us;
    feedback.motor_position = finite_or_zero(out->motor_position_rad);
    feedback.motor_velocity =
        finite_or_zero(actuator_motor_from_output(out->speed_rad_s, drive_config->ratio));
    feedback.position =
        out->position_valid ? finite_or_zero(out->position_rad)
        : output_valid      ? finite_or_zero(out->output_position_rad)
                       : actuator_output_from_motor(feedback.motor_position, drive_config->ratio);
    feedback.velocity = finite_or_zero(out->speed_rad_s);
    feedback.iq = finite_or_zero(out->iq_a);
    feedback.load_torque =
        sample_frame->load_torque_valid ? finite_or_zero(sample_frame->load_torque_nm) : 0.0f;
    if (out->alignment_ready && out->offset_ready && isfinite(out->id_a) && isfinite(out->iq_a) &&
        isfinite(drive_config->current.flux_wb) && drive_config->current.flux_wb > 0.0f &&
        isfinite(drive_config->current.inductance_d_h) &&
        isfinite(drive_config->current.inductance_q_h)) {
        const float torque = actuator_electromagnetic_torque(drive_config->pole_pairs,
                                                             drive_config->current.flux_wb,
                                                             drive_config->current.inductance_d_h,
                                                             drive_config->current.inductance_q_h,
                                                             out->id_a,
                                                             out->iq_a);
        if (isfinite(torque)) {
            feedback.electromagnetic_torque = torque;
            feedback.valid |= 128u;
        }
    }
    feedback.bus_voltage = finite_or_zero(sample_frame->bus_v);
    feedback.inverter_temperature = low_pass_step(&host_state->inverter_temperature,
                                                  sample_frame->inverter_temperature_c,
                                                  sample_frame->inverter_temperature_valid,
                                                  sample_frame->now_us,
                                                  drive_config->inverter_temperature_filter_us);
    feedback.motor_temperature = low_pass_step(&host_state->motor_temperature,
                                               sample_frame->motor_temperature_c,
                                               sample_frame->motor_temperature_valid,
                                               sample_frame->now_us,
                                               drive_config->motor_temperature_filter_us);
    const uint32_t publication = mailbox->publication & ~1u;
    mailbox->publication = publication + 1u;
    atomic_thread_fence(memory_order_seq_cst);
    mailbox->status = host_state->feedback_status;
    mailbox->source = host_state->feedback_source;
    mailbox->accepted_commit = host_state->last_commit;
    mailbox->accepted_session = host_state->accepted_session;
    mailbox->feedback = feedback;
    mailbox->command_echo = (HostCommandEcho){
        .magic = 0x31444d43u,
        .commit = host_state->command_commit,
        .session = host_state->command_session,
        .flags =
            (host_state->command_commit ? 1u : 0u) |
            (host_state->owner && !host_state->timed_out && !host_state->command_bad ? 2u : 0u),
        .speed_rad_s = host_state->speed_rad_s,
        .iq_a = host_state->iq_a,
        .controlword = host_state->command_controlword,
        .mode = host_state->mode,
        .features =
            HOST_FEATURE_UNIFIED_ERRORS | HOST_FEATURE_TORQUE_LOOP_PDO |
            (drive_config->friction_identification_enabled ? HOST_FEATURE_FRICTION_TEMPERATURE
                                                           : 0u) |
            (drive_config->torque.controller.enabled ? HOST_FEATURE_TORQUE_CLOSED_LOOP : 0u) |
            (out->torque_limited ? HOST_FEATURE_TORQUE_LIMITED : 0u),
        .reserved_word = host_capabilities(drive_config)};
    if (mailbox->version >= 4u)
        mailbox->reserved_out = host_feedback_checksum(mailbox);
    atomic_thread_fence(memory_order_seq_cst);
    mailbox->publication = publication + 2u;
}
