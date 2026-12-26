    add(sdo,
        limits,
        0x4101,
        SDO_TYPE_FLOAT32,
        SDO_FLAG_DISABLED | SDO_FLAG_INTEGER,
        "速度源",
        "速度计算方式",
        "",
        0,
        1);
    add(sdo,
        limits,
#include "sdo_catalog_feedback_definition_id.inc"
        SDO_TYPE_FLOAT32,
        SDO_FLAG_DISABLED,
        "速度源",
#include "sdo_catalog_feedback_definition_name.inc"
        "Hz",
        0.001f,
        nextafterf(500000.0f / limits->task_period_us[TASK_CONTROL], 0));

    const bool torque_units = limits->torque_calibration.count != 0u;
    const uint32_t base = torque_units ? 0x4404u : 0x4402u;
    add(sdo,
        limits,
        base,
        SDO_TYPE_FLOAT32,
        0,
        "速度环",
        "Kp",
        torque_units ? "N*m/(rad/s)" : "A/(rad/s)",
        0,
        1000);
    add(sdo,
        limits,
        base + 1u,
        SDO_TYPE_FLOAT32,
        0,
        "速度环",
        "Ki",
        torque_units ? "N*m/rad" : "A/rad",
        0,
        1000);
