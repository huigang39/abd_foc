#include "current_controller.h"
#include "angle_delay.h"
#include "current_math.h"
#include <math.h>
#include <stddef.h>
#include <string.h>

static float magnitude(float x, float y) {
    const float largest = fmaxf(fabsf(x), fabsf(y));
    if (isfinite(x) && isfinite(y)) {
        if (largest == 0)
            return 0;
        if (largest >= 0x1p-50f && largest <= 0x1p50f)
            return sqrtf(x * x + y * y);
    }
    return hypotf(x, y);
}

bool current_controller_step_with_feedforward(const CurrentControllerConfig *controller_config,
                                              CurrentControllerState *controller_state,
                                              const float phase_a[3],
                                              float angle_rad,
                                              float electrical_speed_rad_s,
                                              float id_reference_a,
                                              float iq_reference_a,
                                              float extra_vd_ff_v,
                                              float extra_vq_ff_v,
                                              float voltage_limit_v,
                                              float dt_s,
                                              CurrentControllerOutput *output) {
    if (output == NULL)
        return false;
    *output = (CurrentControllerOutput){0};
    if (controller_config == NULL || controller_state == NULL || phase_a == NULL ||
        !isfinite(angle_rad) || !isfinite(electrical_speed_rad_s) || !isfinite(id_reference_a) ||
        !isfinite(iq_reference_a) || !isfinite(extra_vd_ff_v) || !isfinite(extra_vq_ff_v) ||
        !isfinite(dt_s) || dt_s <= 0.0f || !isfinite(voltage_limit_v) || voltage_limit_v <= 0.0f) {
        current_controller_reset(controller_state);
        return false;
    }
    if (!controller_state->configuration_valid ||
        memcmp(controller_config, &controller_state->configuration, sizeof(*controller_config))) {
        if (!current_controller_validate(controller_config)) {
            current_controller_reset(controller_state);
            return false;
        }
        controller_state->configuration = *controller_config;
        controller_state->configuration_valid = true;
    }
    for (unsigned i = 0; i < 3; ++i)
        if (!isfinite(phase_a[i])) {
            current_controller_reset(controller_state);
            return false;
        }
    const float reference_magnitude_a = magnitude(id_reference_a, iq_reference_a);
    if (!isfinite(reference_magnitude_a)) {
        current_controller_reset(controller_state);
        return false;
    }
    if (reference_magnitude_a > controller_config->current_limit_a) {
        const float scale = controller_config->current_limit_a / reference_magnitude_a;
        id_reference_a *= scale;
        iq_reference_a *= scale;
    }
    const float current_alpha_a = (2.0f * phase_a[0] - phase_a[1] - phase_a[2]) / 3.0f;
    const float current_beta_a = (phase_a[1] - phase_a[2]) * 0.5773502691896258f;

    controller_state->previous_angle = angle_rad;
    controller_state->have_angle = true;
    const float predicted_angle_rad = angle_delay_predict(
        angle_rad, electrical_speed_rad_s, dt_s, controller_config->angle_delay_cycles);
    if (!isfinite(predicted_angle_rad)) {
        current_controller_reset(controller_state);
        return false;
    }
    float sine, cosine;
    current_sincos(predicted_angle_rad, &sine, &cosine);
    const float id_a = cosine * current_alpha_a + sine * current_beta_a,
                iq_a = -sine * current_alpha_a + cosine * current_beta_a;
    const float feedforward_d_v =
        (controller_config->feedforward
             ? controller_config->resistance_ohm * id_reference_a -
                   electrical_speed_rad_s * controller_config->inductance_q_h * iq_a
             : 0.0f) +
        extra_vd_ff_v;
    const float feedforward_q_v =
        (controller_config->feedforward
             ? controller_config->resistance_ohm * iq_reference_a +
                   electrical_speed_rad_s *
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
    const float voltage_magnitude_v = magnitude(voltage_d_v, voltage_q_v);
    if (!isfinite(voltage_magnitude_v) || !isfinite(candidate_d) || !isfinite(candidate_q)) {
        current_controller_reset(controller_state);
        return false;
    }
    if (voltage_magnitude_v > voltage_limit_v) {
        const float scale = voltage_limit_v / voltage_magnitude_v;
        voltage_d_v *= scale;
        voltage_q_v *= scale;
    }

    controller_state->integral_d = fmaxf(
        -voltage_limit_v, fminf(voltage_limit_v, voltage_d_v - proportional_d_v - feedforward_d_v));
    controller_state->integral_q = fmaxf(
        -voltage_limit_v, fminf(voltage_limit_v, voltage_q_v - proportional_q_v - feedforward_q_v));
    output->alpha_v = cosine * voltage_d_v - sine * voltage_q_v;
    output->beta_v = sine * voltage_d_v + cosine * voltage_q_v;
    output->id_a = id_a;
    output->iq_a = iq_a;
    if (!isfinite(output->alpha_v) || !isfinite(output->beta_v)) {
        *output = (CurrentControllerOutput){0};
        current_controller_reset(controller_state);
        return false;
    }
    return true;
}

bool current_controller_step_with_speed(const CurrentControllerConfig *controller_config,
                                        CurrentControllerState *controller_state,
                                        const float phase_a[3],
                                        float angle_rad,
                                        float electrical_speed_rad_s,
                                        float id_reference_a,
                                        float iq_reference_a,
                                        float voltage_limit_v,
                                        float dt_s,
                                        CurrentControllerOutput *output) {
    return current_controller_step_with_feedforward(controller_config,
                                                    controller_state,
                                                    phase_a,
                                                    angle_rad,
                                                    electrical_speed_rad_s,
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
    const float speed_rad_s = state && state->have_angle && dt_s > 0
                                  ? current_wrap_angle(angle_rad - state->previous_angle) / dt_s
                                  : 0;
    return current_controller_step_with_speed(config,
                                              state,
                                              phase_a,
                                              angle_rad,
                                              speed_rad_s,
                                              id_ref_a,
                                              iq_ref_a,
                                              voltage_limit_v,
                                              dt_s,
                                              output);
}
