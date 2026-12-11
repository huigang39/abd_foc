#include "calibration.h"
#include "cia402.h"
#include "control.h"
#include "control_exchange.h"
#include "current_client.h"
#include "current_feedback.h"
#include "current_service.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include <math.h>
#include <stdlib.h>

#if defined(_WIN32)
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif
typedef struct {
  float phase[3], bus, motor_angle, output_angle, motor_temperature,
      inverter_temperature, load, target, forced_angle;
  unsigned now_us, mode, flags;
} SimInput;

typedef struct {
  float duty[3], id, iq, iq_reference, speed;
  unsigned faults, warnings, flags;
} SimOutput;

typedef struct {
  DriveState drive;
  CurrentTransport transport;
  CurrentService current;
  CurrentClient hardware;
  ControlExchange application;
  DriveOutput output;
  DriveSetpoint setpoint;
  TaskScheduler scheduler;
  unsigned statusword;
  bool calibrate;
  bool command_started;
  ControlMode mode;
  float target;
  unsigned setpoint_sequence;
} Simulation;

static _Thread_local uint32_t simulation_now_us;

static uint32_t clock_us(void) { return simulation_now_us; }

static void notify(void *context) { current_service_poll(context, clock_us); }

EXPORT unsigned abd_sim_abi(void) { return 2u; }

EXPORT void *abd_sim_create(unsigned prealigned) {
  Simulation *s = calloc(1, sizeof(*s));
  if (!s)
    return NULL;
  current_transport_init(&s->transport, 1);
  uint32_t background_period_us = project_config.task_period_us[0];
  for (unsigned i = 1; i < TASK_COUNT; ++i)
    if (project_config.task_period_us[i] < background_period_us)
      background_period_us = project_config.task_period_us[i];
  const uint64_t reference_timeout_us =
      (uint64_t)(background_period_us > project_config.sample_period_us
                     ? background_period_us
                     : project_config.sample_period_us) *
      4u;
  if (!background_period_us || reference_timeout_us >= 0x80000000u) {
    free(s);
    return NULL;
  }
  if (!drive_init(&s->drive, &project_config) ||
      !current_service_init(&s->current, &project_current_config,
                            &s->transport.requests, &s->transport.responses, 1,
                            project_config.control_budget_us,
                            project_config.control_budget_us) ||
      !current_client_init(&s->hardware, &s->transport,
                           project_config.control_budget_us,
                           (uint32_t)reference_timeout_us) ||
      !control_exchange_init(&s->application, &s->transport,
                             project_config.sample_period_us * 4u) ||
      !scheduler_init(&s->scheduler, project_config.task_period_us,
                      project_config.task_priority, 0)) {
    free(s);
    return NULL;
  }
  s->statusword = 0x40u;
  s->calibrate = !prealigned && project_config.calibration_enabled;
  if (prealigned && !calibration_set_alignment(&s->drive, 0.0f, 1)) {
    free(s);
    return NULL;
  }
  drive_state_setpoint(&s->drive, &s->setpoint);
  control_exchange_publish(&s->application, &s->setpoint, 0);
  return s;
}

EXPORT void abd_sim_destroy(void *state) { free(state); }

EXPORT void abd_sim_step(void *state, const SimInput *in, SimOutput *out) {
  Simulation *s = state;
  DriveState *d = &s->drive;
  simulation_now_us = in->now_us;
  DriveFrame frame = {.bus_v = in->bus,
                      .motor_angle_rad = in->motor_angle,
                      .motor_sample_us = in->now_us,
                      .output_angle_rad = in->output_angle,
                      .motor_valid = (in->flags & 1u) == 0,
                      .output_valid = (in->flags & 2u) == 0,
                      .motor_temperature_c = in->motor_temperature,
                      .inverter_temperature_c = in->inverter_temperature,
                      .motor_temperature_valid = true,
                      .inverter_temperature_valid = true,
                      .load_torque_nm = in->load,
                      .load_torque_valid = true,
                      .now_us = in->now_us};
  for (unsigned i = 0; i < 3; i++)
    frame.phase_adc[i] = 0.5f + in->phase[i] / d->config.adc_current_scale_a[i];

  current_client_step(&s->hardware, &frame, clock_us, notify, &s->current,
                      &s->output);
  current_client_commit(&s->hardware, in->now_us, &s->output);
  const unsigned ready = scheduler_poll(&s->scheduler, in->now_us);
  if (ready) {
    DriveSample sample;
    control_exchange_read(&s->application, clock_us, &sample);
    drive_state_capture(d, &sample);
    if (ready & (1u << TASK_DIAGNOSTICS))
      control_exchange_request_diagnostics(&s->application);
    DriveMonitor monitor = s->application.monitor;
    if (!s->application.healthy)
      monitor.events |= FAULT_TIMING;
    for (unsigned index = 0; index < TASK_COUNT; ++index) {
      const unsigned task = s->scheduler.order[index];
      if (!(ready & (1u << task)) &&
          !(task == TASK_DIAGNOSTICS && s->application.monitor_ready))
        continue;
      if (task == TASK_DIAGNOSTICS &&
          (s->application.monitor_ready ||
           (!s->application.healthy && (ready & (1u << TASK_DIAGNOSTICS)))))
        fault_update_diagnostics(
            d, &monitor, in->now_us,
            s->application.monitor_ready
                ? s->application.diagnostics_elapsed_us
                : s->scheduler.tasks[TASK_DIAGNOSTICS].elapsed_us);
      if (task == TASK_CONTROL)
        control_loop_step(d, s->scheduler.tasks[TASK_CONTROL].elapsed_us);
      if (task == TASK_COMMUNICATION) {
        const DriveOutput *previous = &d->previous_output;
        const ControlMode mode = in->mode < CONTROL_MODE_COUNT
                                     ? (ControlMode)in->mode
                                     : CONTROL_MODE_COUNT;
        const bool valid =
            mode < CONTROL_MODE_COUNT &&
            (d->config.supported_modes & CONTROL_MODE_BIT(mode)) &&
            isfinite(in->target) && isfinite(in->forced_angle);
        const bool no_alignment =
            control_mode_is_open_loop(mode) || mode == CONTROL_MODE_HM;
        const uint32_t faults =
            no_alignment ? previous->faults & ~(uint32_t)FAULT_ELECTRICAL_OFFSET
                         : previous->faults;
        if (s->calibrate && d->aligned)
          s->calibrate = false;
        const bool calibration = !no_alignment && s->calibrate &&
                                 previous->offset_ready &&
                                 !d->calibration_error;
        if (faults)
          s->statusword = 8u;
        else {
          const unsigned word = s->statusword == 0x40u   ? 6u
                                : s->statusword == 0x21u ? 7u
                                                         : 15u;
          s->statusword = cia402_transition(
              (uint16_t)s->statusword, (uint16_t)word,
              previous->offset_ready &&
                  (previous->alignment_ready ||
                   d->config.angle_source == ANGLE_FORCED || no_alignment) &&
                  !calibration);
        }
        float iq = 0.0f;
        const bool effort_valid = mode != CONTROL_MODE_CST ||
                                  actuator_effort_to_current(
                                      &d->config.torque_calibration, in->target,
                                      d->config.current.current_limit_a, &iq);
        const bool enabled = valid && effort_valid && s->statusword == 0x27u;
        if (enabled && (!s->command_started || s->mode != mode ||
                        (mode == CONTROL_MODE_PP && s->target != in->target)))
          ++s->setpoint_sequence;
        s->command_started = enabled;
        s->mode = mode;
        s->target = in->target;
        DriveCommand command = {
            .valid = valid && effort_valid,
            .enable = enabled,
            .calibrate = calibration,
            .mode = mode,
            .controlword =
                enabled && (mode == CONTROL_MODE_PP || mode == CONTROL_MODE_HM)
                    ? 0x3fu
                    : (enabled ? 15u : 0u),
            .setpoint_sequence = s->setpoint_sequence,
            .iq_a = iq,
            .position_rad = mode == CONTROL_MODE_PP ||
                                    mode == CONTROL_MODE_CSP ||
                                    mode == CONTROL_MODE_PD
                                ? in->target
                                : 0.0f,
            .effort = mode == CONTROL_MODE_CST || mode == CONTROL_MODE_PT
                          ? in->target
                          : 0.0f,
            .speed_rad_s =
                mode == CONTROL_MODE_CSV || mode == CONTROL_MODE_PV ||
                        mode == CONTROL_MODE_IF || mode == CONTROL_MODE_VF
                    ? in->target
                    : 0.0f,
            .forced_angle_rad = in->forced_angle,
            .issued_us = in->now_us};
        drive_state_command(d, &command);
      }
      if (task == TASK_CALIBRATION)
        calibration_step(d, s->scheduler.tasks[TASK_CALIBRATION].elapsed_us);
    }
    drive_state_setpoint(d, &s->setpoint);
    control_exchange_publish(&s->application, &s->setpoint, in->now_us);
  }
  const DriveOutput *output = &s->output;
  for (unsigned i = 0; i < 3; i++)
    out->duty[i] = output->duty[i];
  out->id = output->id_a;
  out->iq = output->iq_a;
  out->iq_reference = s->setpoint.iq_a;
  out->speed = d->previous_output.speed_rad_s;
  out->faults = d->previous_output.faults;
  if (control_mode_is_open_loop(s->mode) || s->mode == CONTROL_MODE_HM)
    out->faults &= ~(uint32_t)FAULT_ELECTRICAL_OFFSET;
  out->warnings = d->previous_output.warnings;
  out->flags = (output->gate_enabled ? 1u : 0u) |
               (output->offset_ready ? 2u : 0u) | (d->aligned ? 4u : 0u) |
               (d->calibrating ? 8u : 0u);
}
