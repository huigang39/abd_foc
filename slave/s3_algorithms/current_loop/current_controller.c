#include "current_controller.h"
#include "angle_delay.h"
#include "angle_math.h"
#include <math.h>
#include <stddef.h>
#include <string.h>

static inline bool controller_config_equal(const CurrentControllerConfig *a,
                                           const CurrentControllerConfig *b) {
    return a->kp_d == b->kp_d && a->kp_q == b->kp_q && a->ki == b->ki &&
           a->current_limit_a == b->current_limit_a && a->feedforward == b->feedforward &&
           a->angle_delay_cycles == b->angle_delay_cycles &&
           a->deadtime_compensation == b->deadtime_compensation &&
           a->resistance_ohm == b->resistance_ohm && a->inductance_d_h == b->inductance_d_h &&
           a->inductance_q_h == b->inductance_q_h && a->flux_wb == b->flux_wb;
}

FAST_FUNC static bool limit_vector(float *x, float *y, float limit) {
    if (!isfinite(*x) || !isfinite(*y))
        return false;
    const float largest = fmaxf(fabsf(*x), fabsf(*y));
    if (largest == 0.0f)
        return true;
    float length;
    if (largest >= 0x1p-50f && largest <= 0x1p50f) {
        const float squared = *x * *x + *y * *y;
        if (limit >= 0x1p-50f && limit <= 0x1p50f && squared < limit * limit)
            return true;
        length = sqrtf(squared);
    } else {
        length = hypotf(*x, *y);
        if (!isfinite(length))
            return false;
    }
    if (length > limit) {
        const float scale = limit / length;
        *x *= scale;
        *y *= scale;
    }
    return true;
}

FAST_FUNC bool current_controller_step_ab(const CurrentControllerConfig *controller_config,
                                          CurrentControllerState *controller_state,
                                          CurrentVector phase,
                                          float angle_rad,
                                          float electrical_velocity_rad_s,
                                          float id_reference_a,
                                          float iq_reference_a,
                                          float extra_vd_ff_v,
                                          float extra_vq_ff_v,
                                          float voltage_limit_v,
                                          float dt_s,
                                          CurrentControllerOutput *output) {
    if (output == NULL)
        return false;
    if (controller_config == NULL || controller_state == NULL || !isfinite(phase.alpha_a) ||
        !isfinite(phase.beta_a) || !isfinite(angle_rad) || !isfinite(electrical_velocity_rad_s) ||
        !isfinite(id_reference_a) || !isfinite(iq_reference_a) || !isfinite(extra_vd_ff_v) ||
        !isfinite(extra_vq_ff_v) || !isfinite(dt_s) || dt_s <= 0.0f || !isfinite(voltage_limit_v) ||
        voltage_limit_v <= 0.0f) {
        *output = (CurrentControllerOutput){0};
        current_controller_reset(controller_state);
        return false;
    }
    if (!controller_state->configuration_valid ||
        (controller_config != &controller_state->configuration &&
         !controller_config_equal(controller_config, &controller_state->configuration))) {
        if (!current_controller_validate(controller_config)) {
            *output = (CurrentControllerOutput){0};
            current_controller_reset(controller_state);
            return false;
        }
        controller_state->configuration = *controller_config;
        controller_state->configuration_valid = true;
    }
    if (!limit_vector(&id_reference_a, &iq_reference_a, controller_config->current_limit_a)) {
        *output = (CurrentControllerOutput){0};
        current_controller_reset(controller_state);
        return false;
    }

    controller_state->previous_angle = angle_rad;
    controller_state->have_angle = true;
    const float predicted_angle_rad = angle_delay_predict(
        angle_rad, electrical_velocity_rad_s, dt_s, controller_config->angle_delay_cycles);
    if (!isfinite(predicted_angle_rad)) {
        *output = (CurrentControllerOutput){0};
        current_controller_reset(controller_state);
        return false;
    }
    float sine, cosine;
    angle_sincos(predicted_angle_rad, &sine, &cosine);
    const float id_a = cosine * phase.alpha_a + sine * phase.beta_a,
                iq_a = -sine * phase.alpha_a + cosine * phase.beta_a;
    const float feedforward_d_v =
        (controller_config->feedforward
             ? controller_config->resistance_ohm * id_reference_a -
                   electrical_velocity_rad_s * controller_config->inductance_q_h * iq_a
             : 0.0f) +
        extra_vd_ff_v;
    const float feedforward_q_v =
        (controller_config->feedforward
             ? controller_config->resistance_ohm * iq_reference_a +
                   electrical_velocity_rad_s *
                       (controller_config->inductance_d_h * id_a + controller_config->flux_wb)
             : 0.0f) +
        extra_vq_ff_v;
    const float error_d_a = id_reference_a - id_a, error_q_a = iq_reference_a - iq_a;
    const float proportional_d_v = controller_config->kp_d * error_d_a,
                proportional_q_v = controller_config->kp_q * error_q_a;
    if (controller_state->have_gains) {
        controller_state->integral_d +=
            (controller_state->previous_kp_d - controller_config->kp_d) * error_d_a;
        controller_state->integral_q +=
            (controller_state->previous_kp_q - controller_config->kp_q) * error_q_a;
    }
    controller_state->previous_kp_d = controller_config->kp_d;
    controller_state->previous_kp_q = controller_config->kp_q;
    controller_state->have_gains = true;
    const float candidate_d =
        controller_state->integral_d + controller_config->ki * dt_s * error_d_a;
    const float candidate_q =
        controller_state->integral_q + controller_config->ki * dt_s * error_q_a;
    float voltage_d_v = proportional_d_v + candidate_d + feedforward_d_v,
          voltage_q_v = proportional_q_v + candidate_q + feedforward_q_v;
    if (!isfinite(candidate_d) || !isfinite(candidate_q) ||
        !limit_vector(&voltage_d_v, &voltage_q_v, voltage_limit_v)) {
        *output = (CurrentControllerOutput){0};
        current_controller_reset(controller_state);
        return false;
    }

    controller_state->integral_d = fmaxf(
        -voltage_limit_v, fminf(voltage_limit_v, voltage_d_v - proportional_d_v - feedforward_d_v));
    controller_state->integral_q = fmaxf(
        -voltage_limit_v, fminf(voltage_limit_v, voltage_q_v - proportional_q_v - feedforward_q_v));
    output->alpha_v = cosine * voltage_d_v - sine * voltage_q_v;
    output->beta_v = sine * voltage_d_v + cosine * voltage_q_v;
    output->sine = sine;
    output->cosine = cosine;
    output->id_a = id_a;
    output->iq_a = iq_a;
    if (!isfinite(output->alpha_v) || !isfinite(output->beta_v)) {
        *output = (CurrentControllerOutput){0};
        current_controller_reset(controller_state);
        return false;
    }
    return true;
}

bool current_controller_step_with_feedforward(const CurrentControllerConfig *controller_config,
                                              CurrentControllerState *controller_state,
                                              const float phase_a[3],
                                              float angle_rad,
                                              float electrical_velocity_rad_s,
                                              float id_reference_a,
                                              float iq_reference_a,
                                              float extra_vd_ff_v,
                                              float extra_vq_ff_v,
                                              float voltage_limit_v,
                                              float dt_s,
                                              CurrentControllerOutput *output) {
    if (!phase_a) {
        if (output) {
            *output = (CurrentControllerOutput){0};
            current_controller_reset(controller_state);
        }
        return false;
    }
    return current_controller_step_ab(controller_config,
                                      controller_state,
                                      current_clarke(phase_a),
                                      angle_rad,
                                      electrical_velocity_rad_s,
                                      id_reference_a,
                                      iq_reference_a,
                                      extra_vd_ff_v,
                                      extra_vq_ff_v,
                                      voltage_limit_v,
                                      dt_s,
                                      output);
}

bool current_controller_step_with_velocity(const CurrentControllerConfig *controller_config,
                                           CurrentControllerState *controller_state,
                                           const float phase_a[3],
                                           float angle_rad,
                                           float electrical_velocity_rad_s,
                                           float id_reference_a,
                                           float iq_reference_a,
                                           float voltage_limit_v,
                                           float dt_s,
                                           CurrentControllerOutput *output) {
    return current_controller_step_with_feedforward(controller_config,
                                                    controller_state,
                                                    phase_a,
                                                    angle_rad,
                                                    electrical_velocity_rad_s,
                                                    id_reference_a,
                                                    iq_reference_a,
                                                    0.0f,
                                                    0.0f,
                                                    voltage_limit_v,
                                                    dt_s,
                                                    output);
}

bool current_controller_step(const CurrentControllerConfig *config,
                             CurrentControllerState *state,
                             const float phase_a[3],
                             float angle_rad,
                             float id_ref_a,
                             float iq_ref_a,
                             float voltage_limit_v,
                             float dt_s,
                             CurrentControllerOutput *output) {
    const float velocity_rad_s = state && state->have_angle && dt_s > 0
                                     ? angle_wrap_signed(angle_rad - state->previous_angle) / dt_s
                                     : 0;
    return current_controller_step_with_velocity(config,
                                                 state,
                                                 phase_a,
                                                 angle_rad,
                                                 velocity_rad_s,
                                                 id_ref_a,
                                                 iq_ref_a,
                                                 voltage_limit_v,
                                                 dt_s,
                                                 output);
}
