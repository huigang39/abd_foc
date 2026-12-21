use serde_json::{Value, json};
use std::fmt::Write;

#[derive(Clone, Copy)]
enum Encoding {
    Float,
    Integer,
    Milliseconds,
}

struct Field {
    id: u32,
    path: &'static str,
    group: &'static str,
    name: &'static str,
    unit: &'static str,
    value: f64,
    min: f64,
    max: f64,
    encoding: Encoding,
    requires_reboot: bool,
}

fn is_reboot_field(id: u32) -> bool {
    matches!(
        id,
        0x7007 | 0x700B | 0x700E | 0x7010 | 0x6108 | 0x6109 | 0x710A | 0x7112
    )
}

fn fields(values: &Value) -> Vec<Field> {
    use Encoding::*;
    let config = &values["config"];
    let modes = config["supported_modes"].as_u64().unwrap_or(0);
    let flags = config["fault_enabled_mask"].as_u64().unwrap_or(0);
    let mode = |bit: u32| modes & (1u64 << bit) != 0;
    let pp = mode(3);
    let pv = mode(4);
    let pt = mode(5);
    let max_speed = config["open_loop"]["speed_limit_rad_s"]
        .as_f64()
        .unwrap_or(0.);
    let current = config["current"]["current_limit_a"].as_f64().unwrap_or(0.);
    let mut rows = Vec::new();
    let mut add = |id, path: &'static str, group, name, unit, min: f64, max: f64, encoding| {
        let val = path.split('.').fold(config, |v, k| &v[k]);
        if let Some(mut value) = val.as_f64() {
            if matches!(encoding, Milliseconds) {
                value *= 0.001;
            }
            rows.push(Field {
                id,
                path,
                group,
                name,
                unit,
                value,
                min,
                max,
                encoding,
                requires_reboot: is_reboot_field(id),
            });
        }
    };
    for (id, path, label, unit) in [
        (0x7003, "current.resistance_ohm", "相电阻", "Ω"),
        (0x7004, "current.inductance_d_h", "直轴电感 Ld", "H"),
        (0x7005, "current.inductance_q_h", "交轴电感 Lq", "H"),
        (0x7006, "current.flux_wb", "永磁磁链", "Wb"),
    ] {
        if id != 0x7006
            || config["current"]["flux_wb"]
                .as_f64()
                .is_some_and(|n| n > 0.)
        {
            add(id, path, "电机参数", label, unit, 1e-10, 1e6, Float);
        }
    }
    add(
        0x7007,
        "pole_pairs",
        "电机参数",
        "极对数",
        "对",
        1.,
        65535.,
        Integer,
    );
    for (id, path, label, unit) in [
        (0x7008, "actuator_rated_current_a", "额定电流", "A"),
        (0x7009, "motor_rated_speed_rpm", "额定速度", "rpm"),
        (0x700A, "motor_max_speed_rpm", "峰值速度", "rpm"),
    ] {
        add(id, path, "电机参数", label, unit, 1e-6, 1e6, Float);
    }
    add(
        0x700B,
        "ratio",
        "减速器参数",
        "减速比",
        ":1",
        1.,
        1e6,
        Float,
    );
    for (id, path, label) in [
        (0x700C, "rated_output_torque_nm", "额定输出力矩"),
        (0x700D, "max_output_torque_nm", "峰值输出力矩"),
    ] {
        add(id, path, "减速器参数", label, "N·m", 0., 1e6, Float);
    }
    add(
        0x7108,
        "board_rated_current_a",
        "电流采样",
        "额定电流",
        "A",
        0.001,
        100000.,
        Float,
    );
    add(
        0x710A,
        "board_ntc_model",
        "驱动板选型",
        "NTC 型号",
        "",
        1.,
        4.,
        Integer,
    );
    add(
        0x7112,
        "board_bus_scale",
        "电压采样",
        "母线电压转换系数",
        "V/V",
        0.001,
        10000.,
        Float,
    );
    let has_fault = |kind: &str| {
        crate::firmware_policy::fault_mask(kind).is_some_and(|mask| flags & u64::from(mask) != 0)
    };
    for (kind, id, path, group, label, min) in [
        (
            "command",
            0x7231,
            "command_timeout_us",
            "指令超时",
            "指令超时",
            0.001,
        ),
        (
            "encoder_timeout",
            0x7232,
            "motor_fresh_timeout_us",
            "编码器通信超时",
            "电机轴编码器超时",
            0.001,
        ),
        (
            "encoder_timeout",
            0x7233,
            "output_fresh_timeout_us",
            "编码器通信超时",
            "输出轴编码器超时",
            0.001,
        ),
        (
            "encoder_checksum",
            0x7234,
            "checksum_failure_us",
            "编码器校验",
            "持续失败时间",
            0.,
        ),
        (
            "torque_timeout",
            0x7235,
            "torque_fresh_us",
            "力矩传感器超时",
            "通信超时",
            0.001,
        ),
        (
            "torque_checksum",
            0x7236,
            "torque_checksum_us",
            "力矩传感器校验",
            "持续失败时间",
            0.,
        ),
    ] {
        if has_fault(kind) {
            add(id, path, group, label, "ms", min, 2147483.5, Milliseconds);
        }
    }
    add(
        0x700E,
        "motor_ntc_model",
        "电机参数",
        "NTC 型号",
        "",
        1.,
        4.,
        Integer,
    );
    add(
        0x7010,
        "encoder_baud",
        "编码器",
        "编码器波特率",
        "bps",
        9600.,
        6250000.,
        Integer,
    );
    add(
        0x6108,
        "torque_sensor_model",
        "力矩传感器",
        "力矩传感器型号",
        "",
        1.,
        3.,
        Integer,
    );
    add(
        0x6109,
        "torque_sensor_baud",
        "力矩传感器",
        "力矩传感器波特率",
        "bps",
        9600.,
        6250000.,
        Integer,
    );
    let max_divider = (1e6 / config["task_period_us"][3].as_f64().unwrap_or(1e6))
        .floor()
        .clamp(1., 65535.);
    let outer_divider_label = if config["torque"]["controller"]["configured"] == true {
        "力矩环分频系数"
    } else {
        "控制任务分频系数"
    };
    if values["speedEnabled"] == true && (mode(1) || pp || pv || mode(7)) {
        add(
            0x4004,
            "loop_dividers.speed",
            "速度环",
            outer_divider_label,
            "",
            1.,
            max_divider,
            Integer,
        );
    }
    if pp || mode(7) {
        add(
            0x4204,
            "loop_dividers.position",
            "位置环",
            "速度环分频系数",
            "",
            1.,
            max_divider,
            Integer,
        );
    }
    if config["pd_enabled"] == true {
        add(
            0x4304,
            "loop_dividers.pd",
            "PD 环",
            outer_divider_label,
            "",
            1.,
            max_divider,
            Integer,
        );
    }
    if mode(8) {
        add(
            0x4401,
            "open_loop.current_a",
            "开环调试",
            "I/F 励磁电流",
            "A",
            0.001,
            current,
            Float,
        );
    }
    if mode(9) {
        add(
            0x4402,
            "open_loop.volts_per_hz",
            "开环调试",
            "V/F 电压频率比",
            "V/Hz",
            0.000001,
            1e6,
            Float,
        );
        add(
            0x4403,
            "open_loop.boost_v",
            "开环调试",
            "V/F 零速补偿电压",
            "V",
            0.,
            config["bus_max_v"].as_f64().unwrap_or(0.),
            Float,
        );
    }
    if mode(8) || mode(9) {
        add(
            0x4404,
            "open_loop.acceleration",
            "开环调试",
            "开环加减速度",
            "rad/s²",
            0.000001,
            1e6,
            Float,
        );
    }
    if config["torque"]["controller"]["configured"] == true {
        add(
            0x6009,
            "loop_dividers.torque",
            "力矩环",
            "控制任务分频系数",
            "",
            1.,
            max_divider,
            Integer,
        );
    }
    if (pp || pv || pt) && config["profile"]["smoothing_us"].as_u64().unwrap_or(0) > 0 {
        add(
            0x730A,
            "profile.smoothing_us",
            "状态机",
            "平滑时间",
            "ms",
            0.001,
            2147483.,
            Milliseconds,
        );
    }
    if pp {
        add(
            0x7301,
            "profile.velocity_limit",
            "状态机",
            "速度上限",
            "rad/s",
            0.000001,
            max_speed,
            Float,
        );
        add(
            0x7302,
            "profile.position_window",
            "状态机",
            "位置到达窗口",
            "rad",
            0.000001,
            1e6,
            Float,
        );
    }
    if pp || pv {
        add(
            0x7303,
            "profile.acceleration",
            "状态机",
            "加速度",
            "rad/s²",
            0.000001,
            1e6,
            Float,
        );
        add(
            0x7304,
            "profile.deceleration",
            "状态机",
            "减速度",
            "rad/s²",
            0.000001,
            1e6,
            Float,
        );
        add(
            0x7305,
            "profile.velocity_window",
            "状态机",
            "速度到达窗口",
            "rad/s",
            0.000001,
            1e6,
            Float,
        );
    }
    if pt {
        let measured = config["torque_calibration"]["count"].as_u64().unwrap_or(0) > 0;
        add(
            0x7306,
            "profile.effort_slope",
            "状态机",
            "力矩斜率",
            if measured { "N·m/s" } else { "A/s" },
            0.000001,
            1e6,
            Float,
        );
        add(
            0x7307,
            "profile.effort_window",
            "状态机",
            "力矩到达窗口",
            if measured { "N·m" } else { "A" },
            0.000001,
            1e6,
            Float,
        );
    }
    if pp || pv || pt {
        add(
            0x7308,
            "profile.target_time_us",
            "状态机",
            "到达稳定时间",
            "ms",
            0.001,
            2147483.,
            Milliseconds,
        );
    }
    if mode(6) {
        add(
            0x7309,
            "profile.home_offset",
            "状态机",
            "回零偏置",
            "rad",
            -1e9,
            1e9,
            Float,
        );
    }
    if config["phase_loss_enabled"] == true {
        add(
            0x7206,
            "phase_loss_duration_us",
            "电机缺相",
            "缺相判定时间",
            "ms",
            0.001,
            10000.,
            Milliseconds,
        );
    }
    let bus_min = config["bus_min_v"].as_f64().unwrap_or(0.);
    let bus_max = config["bus_max_v"].as_f64().unwrap_or(0.);
    if config["bus_protection_enabled"] == true {
        if has_fault("bus_undervoltage") {
            add(
                0x7207,
                "bus_min_v",
                "母线欠压",
                "母线欠压阈值",
                "V",
                bus_min,
                bus_max,
                Float,
            );
        }
        if has_fault("bus_overvoltage") {
            add(
                0x7208,
                "bus_max_v",
                "母线过压",
                "母线过压阈值",
                "V",
                bus_min,
                bus_max,
                Float,
            );
        }
    }
    for (kind, base, sensor, group, paths) in [
        (
            "motor_overtemperature",
            0x7210,
            "motor_temperature",
            "电机过温",
            [
                "motor_temperature.warning_c",
                "motor_temperature.trip_c",
                "motor_temperature.recovery_c",
            ],
        ),
        (
            "inverter_overtemperature",
            0x7220,
            "inverter_temperature",
            "驱动板过温",
            [
                "inverter_temperature.warning_c",
                "inverter_temperature.trip_c",
                "inverter_temperature.recovery_c",
            ],
        ),
    ] {
        if !has_fault(kind) {
            continue;
        }
        let trip = config[sensor]["trip_c"].as_f64().unwrap_or(0.);
        for (i, name) in ["预警温度", "过温阈值", "恢复温度"].into_iter().enumerate() {
            add(
                base + i as u32 + 1,
                paths[i],
                group,
                name,
                "°C",
                -50.,
                trip,
                Float,
            );
        }
    }
    rows
}

pub(crate) fn preview(values: &Value) -> Vec<Value> {
    fields(values).into_iter().map(|f| json!({
        "storage":f.id,
        "group":f.group,"label":f.name,"unit":f.unit,"value":f.value,"min":f.min,"max":f.max,
        "integer":matches!(f.encoding,Encoding::Integer),"writable":false,"preview":true,
        "requiresDisabled":true,"requiresReboot":f.requires_reboot
    })).collect()
}

pub(super) fn header(values: &Value) -> Result<String, String> {
    let fields = fields(values);
    let mut source = String::from(
        "static float runtime_parameter_value(const DriveConfig *config, uint32_t id) {\n    switch (id) {\n",
    );
    for f in &fields {
        let units = if matches!(f.encoding, Encoding::Milliseconds) {
            " * 0.001f"
        } else {
            ""
        };
        writeln!(
            source,
            "    case 0x{:04X}: return config->{}{units};",
            f.id, f.path
        )
        .unwrap();
    }
    source.push_str("    default: return NAN;\n    }\n}\n\nstatic void runtime_parameter_assign(DriveConfig *config, uint32_t id, float value) {\n    switch (id) {\n");
    for f in &fields {
        let value = match f.encoding {
            Encoding::Float => "value",
            Encoding::Integer => "(uint32_t)value",
            Encoding::Milliseconds => "(uint32_t)roundf(value * 1000.0f)",
        };
        writeln!(
            source,
            "    case 0x{:04X}: config->{} = {value}; break;",
            f.id, f.path
        )
        .unwrap();
    }
    source.push_str("    default: break;\n    }\n}\n\nstatic void runtime_parameter_init(Parameters *parameters, const DriveConfig *limits) {\n");
    for f in &fields {
        if !f.min.is_finite()
            || !f.max.is_finite()
            || f.min > f.max
            || (f.value as f32) < f.min as f32
            || (f.value as f32) > f.max as f32
            || !f.value.is_finite()
            || f.name.len() >= 64
            || f.group.len() >= 32
            || f.unit.len() >= 16
        {
            return Err(format!(
                "{} · {} 的默认值 {} 超出运行参数范围 [{}, {}]",
                f.group, f.name, f.value, f.min, f.max
            ));
        }
        let flags = match (matches!(f.encoding, Encoding::Integer), f.requires_reboot) {
            (true, true) => "PARAMETER_DISABLED | PARAMETER_INTEGER | PARAMETER_REBOOT",
            (true, false) => "PARAMETER_DISABLED | PARAMETER_INTEGER",
            (false, true) => "PARAMETER_DISABLED | PARAMETER_REBOOT",
            (false, false) => "PARAMETER_DISABLED",
        };
        writeln!(source,"    add(parameters, limits, 0x{:04X}, PARAMETER_FLOAT32, {flags},\n        \"{}\", \"{}\", \"{}\", {:.9e}f, {:.9e}f);",f.id,f.group,f.name,f.unit,f.min,f.max).unwrap();
    }
    source.push_str("}\n");
    source.push_str("\nstatic uint16_t runtime_parameter_index(uint32_t id) {\n    static const struct { uint16_t key, index; } entries[] = {\n");
    for (key, param) in crate::sdo::catalog() {
        writeln!(source, "        {{0x{key:04X}, 0x{:04X}}},", param.index).unwrap();
    }
    source.push_str(
        r#"    };
    unsigned lo = 0, hi = sizeof(entries) / sizeof(entries[0]);
    while (lo < hi) {
        const unsigned i = lo + (hi - lo) / 2;
        if (entries[i].key == id)
            return entries[i].index;
        if (entries[i].key < id)
            lo = i + 1;
        else
            hi = i;
    }
    return 0;
}
"#,
    );
    Ok(source)
}
