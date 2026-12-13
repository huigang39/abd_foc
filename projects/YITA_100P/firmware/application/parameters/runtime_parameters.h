static float runtime_parameter_value(const DriveConfig *config, uint32_t id) {
    switch (id) {
    case 0x7003: return config->current.resistance_ohm;
    case 0x7004: return config->current.inductance_d_h;
    case 0x7005: return config->current.inductance_q_h;
    case 0x7006: return config->current.flux_wb;
    case 0x2002: return config->modulation.duty_min;
    case 0x4004: return config->loop_dividers.speed;
    case 0x4202: return config->position.ki;
    case 0x4203: return config->position.kd;
    case 0x4204: return config->loop_dividers.position;
    case 0x4304: return config->loop_dividers.pd;
    case 0x7301: return config->profile.velocity_limit;
    case 0x7302: return config->profile.position_window;
    case 0x7303: return config->profile.acceleration;
    case 0x7304: return config->profile.deceleration;
    case 0x7305: return config->profile.velocity_window;
    case 0x7306: return config->profile.effort_slope;
    case 0x7307: return config->profile.effort_window;
    case 0x7308: return config->profile.target_time_us * 0.001f;
    case 0x7207: return config->bus_min_v;
    case 0x7208: return config->bus_max_v;
    case 0x7211: return config->motor_temperature.warning_c;
    case 0x7212: return config->motor_temperature.trip_c;
    case 0x7213: return config->motor_temperature.recovery_c;
    case 0x7221: return config->inverter_temperature.warning_c;
    case 0x7222: return config->inverter_temperature.trip_c;
    case 0x7223: return config->inverter_temperature.recovery_c;
    default: return NAN;
    }
}

static void runtime_parameter_assign(DriveConfig *config, uint32_t id, float value) {
    switch (id) {
    case 0x7003: config->current.resistance_ohm = value; break;
    case 0x7004: config->current.inductance_d_h = value; break;
    case 0x7005: config->current.inductance_q_h = value; break;
    case 0x7006: config->current.flux_wb = value; break;
    case 0x2002: config->modulation.duty_min = value; break;
    case 0x4004: config->loop_dividers.speed = (uint32_t)value; break;
    case 0x4202: config->position.ki = value; break;
    case 0x4203: config->position.kd = value; break;
    case 0x4204: config->loop_dividers.position = (uint32_t)value; break;
    case 0x4304: config->loop_dividers.pd = (uint32_t)value; break;
    case 0x7301: config->profile.velocity_limit = value; break;
    case 0x7302: config->profile.position_window = value; break;
    case 0x7303: config->profile.acceleration = value; break;
    case 0x7304: config->profile.deceleration = value; break;
    case 0x7305: config->profile.velocity_window = value; break;
    case 0x7306: config->profile.effort_slope = value; break;
    case 0x7307: config->profile.effort_window = value; break;
    case 0x7308: config->profile.target_time_us = (uint32_t)roundf(value * 1000.0f); break;
    case 0x7207: config->bus_min_v = value; break;
    case 0x7208: config->bus_max_v = value; break;
    case 0x7211: config->motor_temperature.warning_c = value; break;
    case 0x7212: config->motor_temperature.trip_c = value; break;
    case 0x7213: config->motor_temperature.recovery_c = value; break;
    case 0x7221: config->inverter_temperature.warning_c = value; break;
    case 0x7222: config->inverter_temperature.trip_c = value; break;
    case 0x7223: config->inverter_temperature.recovery_c = value; break;
    default: break;
    }
}

static void runtime_parameter_init(Parameters *parameters, const DriveConfig *limits) {
    add(parameters, limits, 0x7003, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "执行器", "相电阻", "Ω", 1.000000000e-10f, 1.000000000e6f);
    add(parameters, limits, 0x7004, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "执行器", "直轴电感 Ld", "H", 1.000000000e-10f, 1.000000000e6f);
    add(parameters, limits, 0x7005, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "执行器", "交轴电感 Lq", "H", 1.000000000e-10f, 1.000000000e6f);
    add(parameters, limits, 0x7006, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "执行器", "永磁磁链", "Wb", 1.000000000e-10f, 1.000000000e6f);
    add(parameters, limits, 0x2002, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "调制器", "最小占空比", "", 0.000000000e0f, 1.000000000e0f);
    add(parameters, limits, 0x4004, PARAMETER_FLOAT32, PARAMETER_DISABLED | PARAMETER_INTEGER,
        "速度环", "分频系数", "", 1.000000000e0f, 4.000000000e3f);
    add(parameters, limits, 0x4202, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "位置环", "Ki", "1/s²", 0.000000000e0f, 1.000000000e3f);
    add(parameters, limits, 0x4203, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "位置环", "Kd", "", 0.000000000e0f, 1.000000000e3f);
    add(parameters, limits, 0x4204, PARAMETER_FLOAT32, PARAMETER_DISABLED | PARAMETER_INTEGER,
        "位置环", "分频系数", "", 1.000000000e0f, 4.000000000e3f);
    add(parameters, limits, 0x4304, PARAMETER_FLOAT32, PARAMETER_DISABLED | PARAMETER_INTEGER,
        "PD 环", "分频系数", "", 1.000000000e0f, 4.000000000e3f);
    add(parameters, limits, 0x7301, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "轮廓运动", "轮廓速度上限", "rad/s", 1.000000000e-6f, 1.418082972e1f);
    add(parameters, limits, 0x7302, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "轮廓运动", "位置到达窗口", "rad", 1.000000000e-6f, 1.000000000e6f);
    add(parameters, limits, 0x7303, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "轮廓运动", "轮廓加速度", "rad/s²", 1.000000000e-6f, 1.000000000e6f);
    add(parameters, limits, 0x7304, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "轮廓运动", "轮廓减速度", "rad/s²", 1.000000000e-6f, 1.000000000e6f);
    add(parameters, limits, 0x7305, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "轮廓运动", "速度到达窗口", "rad/s", 1.000000000e-6f, 1.000000000e6f);
    add(parameters, limits, 0x7306, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "轮廓运动", "轮廓力矩斜率", "A/s", 1.000000000e-6f, 1.000000000e6f);
    add(parameters, limits, 0x7307, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "轮廓运动", "力矩到达窗口", "A", 1.000000000e-6f, 1.000000000e6f);
    add(parameters, limits, 0x7308, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "轮廓运动", "到达稳定时间", "ms", 1.000000000e-3f, 2.147483000e6f);
    add(parameters, limits, 0x7207, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "安全保护", "母线欠压阈值", "V", 1.800000000e1f, 6.000000000e1f);
    add(parameters, limits, 0x7208, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "安全保护", "母线过压阈值", "V", 1.800000000e1f, 6.000000000e1f);
    add(parameters, limits, 0x7211, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "电机温度保护", "预警温度", "°C", -5.000000000e1f, 1.050000000e2f);
    add(parameters, limits, 0x7212, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "电机温度保护", "保护温度", "°C", -5.000000000e1f, 1.050000000e2f);
    add(parameters, limits, 0x7213, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "电机温度保护", "恢复温度", "°C", -5.000000000e1f, 1.050000000e2f);
    add(parameters, limits, 0x7221, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "驱动板温度保护", "预警温度", "°C", -5.000000000e1f, 1.050000000e2f);
    add(parameters, limits, 0x7222, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "驱动板温度保护", "保护温度", "°C", -5.000000000e1f, 1.050000000e2f);
    add(parameters, limits, 0x7223, PARAMETER_FLOAT32, PARAMETER_DISABLED,
        "驱动板温度保护", "恢复温度", "°C", -5.000000000e1f, 1.050000000e2f);
}
