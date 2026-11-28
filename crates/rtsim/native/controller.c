/* Host wrapper: compile the same current/speed/modulation sources as firmware.
 * Hardware sampling, PWM timing and the plant are supplied by the simulator. */
#include "current.h"
#include "speed.h"
#include "modulation.h"
#include <stdlib.h>

#define valid sim_svpwm_valid
#define modulation_step sim_svpwm_step
#define modulation_voltage_limit sim_svpwm_limit
#include "../../../codebase/algorithms/modulation/svpwm.c"
#undef valid
#undef modulation_step
#undef modulation_voltage_limit
#define valid sim_spwm_valid
#define modulation_step sim_spwm_step
#define modulation_voltage_limit sim_spwm_limit
#include "../../../codebase/algorithms/modulation/spwm.c"
#undef valid
#undef modulation_step
#undef modulation_voltage_limit

typedef struct { CurrentState current; SpeedState speed; } SimController;
void *sim_controller_create(void) { return calloc(1, sizeof(SimController)); }
void sim_controller_destroy(void *state) { free(state); }

int sim_control_current(void *state, const float *parameters, const float *phase,
    float angle, float reference, float bus, float dt, int spwm, float *duty) {
    SimController *s = state;
    const CurrentConfig c = {
        .kp_d = parameters[0], .kp_q = parameters[1], .ki = parameters[2],
        .current_limit_a = parameters[3], .feedforward = parameters[4] != 0.0f,
        .angle_delay_cycles = parameters[5], .resistance_ohm = parameters[6],
        .inductance_d_h = parameters[7], .inductance_q_h = parameters[8], .flux_wb = parameters[9]
    };
    const ModulationConfig m = { .duty_min = parameters[10], .duty_max = parameters[11] };
    const float limit = spwm ? sim_spwm_limit(&m, bus) : sim_svpwm_limit(&m, bus);
    CurrentOutput out;
    if (!current_step(&c, &s->current, phase, angle, 0.0f, reference, limit, dt, &out)) return 0;
    return spwm ? sim_spwm_step(&m, out.alpha_v, out.beta_v, bus, duty)
                : sim_svpwm_step(&m, out.alpha_v, out.beta_v, bus, duty);
}
int sim_control_speed(void *state, const float *parameters, float reference,
    float measured, float dt, float *iq) {
    SimController *s = state;
    const SpeedConfig c = { .kp = parameters[0], .ki = parameters[1], .kd = parameters[2],
        .current_limit_a = parameters[3], .speed_limit_rad_s = parameters[4] };
    if (!s->speed.initialized && !speed_init(&c, &s->speed)) return 0;
    return speed_step(&c, &s->speed, reference, measured, dt, true, iq);
}
