    add(parameters,
        limits,
#include "parameter_catalog_feedback_definition_id.inc"
        PARAMETER_FLOAT32,
        PARAMETER_DISABLED,
        "速度环",
#include "parameter_catalog_feedback_definition_name.inc"
        "Hz",
        0.001f,
        nextafterf(500000.0f / limits->task_period_us[TASK_CONTROL], 0));

    const bool torque_units = limits->torque_calibration.count != 0u;
    const uint32_t base = torque_units ? 0x4010u : 0x4000u;
    add(parameters,
        limits,
        base + 1u,
        PARAMETER_FLOAT32,
        0,
        "速度环",
        "Kp",
        torque_units ? "N*m/(rad/s)" : "A/(rad/s)",
        0,
        1000);
    add(parameters,
        limits,
        base + 2u,
        PARAMETER_FLOAT32,
        0,
        "速度环",
        "Ki",
        torque_units ? "N*m/rad" : "A/rad",
        0,
        1000);
    add(parameters, limits, base + 3u, PARAMETER_FLOAT32, 0, "速度环", "Kd",
        torque_units ? "N*m/(rad/s²)" : "A/(rad/s²)", 0, 1000);
