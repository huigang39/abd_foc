use serde_json::{Value, json};
use std::fmt::Write;

const MILLIOHM_PER_OHM: f64 = 1_000.0;
const MICROHENRY_PER_HENRY: f64 = 1_000_000.0;
const OHM_PER_KILOOHM: f64 = 1_000.0;

fn clean_scaled_float(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    format!("{value:.12e}").parse::<f64>().unwrap_or(value)
}

#[derive(Clone, Copy)]
enum Encoding {
    Float,
    Double,
    Integer,
    Uint8,
    Milliseconds,
    Seconds,
    Milliohm,
    Kiloohm,
    Microhenry,
    FrequencyHz,
    Squared,
    Degrees,
    CustomFloat,
    CustomInteger,
}

struct Field {
    id: u32,
    path: String,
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
        0x1101
            | 0x110B
            | 0x1201
            | 0x1301..=0x1304
            | 0x1401
            | 0x1402
            | 0x2201..=0x2202
            | 0x2301..=0x2302
            | 0x2401..=0x2402
            | 0x2501..=0x2508
            | 0x2601
            | 0x2701
            | 0xA201..=0xA206
            | 0xA301..=0xA306
            | 0xB101
            | 0xC101..=0xC103
            | 0xD603
            | 0xD604
            | 0xD605
    )
}

#[allow(clippy::too_many_arguments)]
fn push_field(
    rows: &mut Vec<Field>,
    config: &Value,
    id: u32,
    path: &str,
    group: &'static str,
    name: &'static str,
    unit: &'static str,
    min: f64,
    max: f64,
    encoding: Encoding,
    requires_reboot: bool,
) {
    use Encoding::*;
    let val = path.split('.').fold(config, |v, k| {
        if let Some((arr, idx)) = k.split_once('[').and_then(|(a, r)| {
            r.strip_suffix(']')
                .and_then(|n| n.parse::<usize>().ok())
                .map(|i| (a, i))
        }) {
            &v[arr][idx]
        } else {
            &v[k]
        }
    });
    if let Some(mut value) = val.as_f64() {
        match encoding {
            Milliseconds => value *= 0.001,
            Seconds => value *= 1e-6,
            Milliohm => value = clean_scaled_float(value * MILLIOHM_PER_OHM),
            Kiloohm => value = clean_scaled_float(value / OHM_PER_KILOOHM),
            Microhenry => value = clean_scaled_float(value * MICROHENRY_PER_HENRY),
            FrequencyHz => {
                if value <= 0.0 {
                    return;
                }
                value = 1e6 / value;
            }
            Squared => value = value.max(0.0).sqrt(),
            Degrees => value = value.to_degrees(),
            _ => {}
        }
        rows.push(Field {
            id,
            path: path.to_owned(),
            group,
            name,
            unit,
            value,
            min,
            max,
            encoding,
            requires_reboot,
        });
    }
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
    let max_velocity = config["open_loop"]["velocity_limit_rad_s"]
        .as_f64()
        .unwrap_or(0.);
    let mut rows = Vec::new();
    let mut custom_rows = Vec::new();
    let mut add = |id, path: &str, group, name, unit, min: f64, max: f64, encoding| {
        push_field(
            &mut rows,
            config,
            id,
            path,
            group,
            name,
            unit,
            min,
            max,
            encoding,
            is_reboot_field(id),
        );
    };
    let mut add_custom =
        |id, group, name, unit, value: f64, min: f64, max: f64, encoding, reboot: bool| {
            if !value.is_finite() {
                return;
            }
            custom_rows.push(Field {
                id,
                path: String::new(),
                group,
                name,
                unit,
                value,
                min,
                max,
                encoding,
                requires_reboot: reboot,
            });
        };
    add(
        0x1101,
        "pole_pairs",
        "电机参数",
        "极对数",
        "对",
        1.,
        65535.,
        Integer,
    );
    add(
        0x1102,
        "current.resistance_ohm",
        "电机参数",
        "相电阻",
        "mΩ",
        1e-7,
        1e9,
        Milliohm,
    );
    add(
        0x1103,
        "current.inductance_d_h",
        "电机参数",
        "d 轴电感 Ld",
        "μH",
        1e-4,
        1e12,
        Microhenry,
    );
    add(
        0x1104,
        "current.inductance_q_h",
        "电机参数",
        "q 轴电感 Lq",
        "μH",
        1e-4,
        1e12,
        Microhenry,
    );
    if config["current"]["flux_wb"]
        .as_f64()
        .is_some_and(|n| n > 0.)
    {
        add(
            0x1105,
            "current.flux_wb",
            "电机参数",
            "永磁磁链",
            "Wb",
            1e-10,
            1e6,
            Float,
        );
    }
    add(
        0x1106,
        "motor_inertia_kg_m2",
        "电机参数",
        "转子惯量",
        "kg·m²",
        0.,
        1e6,
        Float,
    );
    for (id, path, label, unit) in [
        (0x1107, "actuator_rated_current_a", "额定相电流", "A"),
        (0x1109, "motor_rated_velocity_rpm", "额定转速", "rpm"),
        (0x110A, "motor_max_velocity_rpm", "峰值转速", "rpm"),
    ] {
        add(id, path, "电机参数", label, unit, 1e-6, 1e6, Float);
    }
    add(
        0x1201,
        "ratio",
        "减速器参数",
        "减速比",
        ":1",
        1.,
        1e6,
        Float,
    );
    for (id, path, label) in [
        (0x1202, "rated_output_torque_nm", "额定输出力矩"),
        (0x1203, "max_output_torque_nm", "峰值输出力矩"),
    ] {
        add(id, path, "减速器参数", label, "N·m", 0., 1e6, Float);
    }
    let hpm = config["board_hardware_profile"].as_u64() == Some(1);
    add(
        0x2101,
        "board_rated_current_a",
        "电流采样",
        "额定相电流",
        "A",
        0.001,
        100000.,
        Float,
    );
    add(
        0x2201,
        "board_bus_scale",
        "电压采样",
        "母线电压转换系数",
        "V/V",
        0.001,
        10000.,
        Float,
    );
    if config["board_terminal_scale"]
        .as_f64()
        .is_some_and(|v| v > 0.)
    {
        add(
            0x2202,
            "board_terminal_scale",
            "电压采样",
            "端电压转换系数",
            "V/V",
            0.001,
            10000.,
            Float,
        );
    }
    add(
        0x2301,
        "board_ntc_model",
        "温度采样",
        "NTC 型号",
        "",
        1.,
        4.,
        Integer,
    );
    if config["motor_ntc_divider_ohm"]
        .as_f64()
        .is_some_and(|v| v >= 1.0)
    {
        add(
            0x2302,
            "motor_ntc_divider_ohm",
            "温度采样",
            "电机 NTC 分压电阻",
            "kΩ",
            0.001,
            1000.,
            Kiloohm,
        );
    }
    if let Some(pwm_hz) = config["board_pwm_hz"].as_f64().filter(|v| *v > 0.) {
        add_custom(
            0x2401,
            "PWM",
            "PWM 载波频率",
            "kHz",
            clean_scaled_float(pwm_hz / 1000.0),
            10.,
            if hpm { 40. } else { 100. },
            CustomFloat,
            true,
        );
    }
    if let Some(dt_ns) = config["board_deadtime_ns"].as_f64() {
        add_custom(
            0x2402,
            "PWM",
            "死区时间",
            "ns",
            dt_ns,
            if hpm { 100. } else { 0. },
            if hpm { 2000. } else { 2555. },
            CustomInteger,
            true,
        );
    }
    if config["gate_driver_configurable"] == true {
        if let Some(model) = config["gate_driver_model"].as_f64() {
            add_custom(
                0x2501,
                "栅极驱动器",
                "驱动方案",
                "",
                model,
                0.,
                if hpm { 0. } else { 1. },
                CustomInteger,
                true,
            );
        }
        if !hpm {
            add(
                0x2502,
                "gate_driver_source_high_ma",
                "栅极驱动器",
                "高边开通电流",
                "mA",
                50.,
                1000.,
                Integer,
            );
            add(
                0x2503,
                "gate_driver_sink_high_ma",
                "栅极驱动器",
                "高边关断电流",
                "mA",
                100.,
                2000.,
                Integer,
            );
            add(
                0x2504,
                "gate_driver_source_low_ma",
                "栅极驱动器",
                "低边开通电流",
                "mA",
                50.,
                1000.,
                Integer,
            );
            add(
                0x2505,
                "gate_driver_sink_low_ma",
                "栅极驱动器",
                "低边关断电流",
                "mA",
                100.,
                2000.,
                Integer,
            );
            add(
                0x2506,
                "gate_driver_deadtime_ns",
                "栅极驱动器",
                "栅极死区",
                "ns",
                50.,
                400.,
                Integer,
            );
            add(
                0x2507,
                "gate_driver_vds_mv",
                "栅极驱动器",
                "过流压降",
                "mV",
                60.,
                2000.,
                Integer,
            );
            add(
                0x2508,
                "gate_driver_deglitch_us",
                "栅极驱动器",
                "过流消隐时间",
                "μs",
                1.,
                8.,
                Integer,
            );
        }
    }
    if config["encoder_uart_tx"].as_u64().unwrap_or(0) > 0
        || config["encoder_uart_instance"].as_u64().unwrap_or(0) > 0
    {
        add(
            0x2601,
            "encoder_uart_instance",
            "编码器",
            "通信接口",
            "",
            if hpm { 0. } else { 2. },
            if hpm { 4. } else { 3. },
            Integer,
        );
    }
    if config["torque_uart_instance"].as_u64().unwrap_or(0) > 0 {
        add(
            0x2701,
            "torque_uart_instance",
            "力矩传感器",
            "通信接口",
            "",
            2.,
            3.,
            Integer,
        );
    }
    let has_fault = |kind: &str| {
        crate::firmware_policy::fault_mask(kind).is_some_and(|mask| flags & u64::from(mask) != 0)
    };
    for (kind, id, path, group, label, min) in [
        (
            "command",
            0xD406,
            "command_timeout_us",
            "指令超时",
            "指令超时",
            0.001,
        ),
        (
            "encoder_timeout",
            0xD501,
            "motor_fresh_timeout_us",
            "编码器通信超时",
            "电机轴编码器超时",
            0.001,
        ),
        (
            "encoder_timeout",
            0xD502,
            "output_fresh_timeout_us",
            "编码器通信超时",
            "输出轴编码器超时",
            0.001,
        ),
        (
            "encoder_checksum",
            0xD503,
            "checksum_failure_us",
            "编码器校验",
            "持续失败时间",
            0.,
        ),
        (
            "torque_timeout",
            0xD504,
            "torque_fresh_us",
            "力矩传感器超时",
            "通信超时",
            0.001,
        ),
        (
            "torque_checksum",
            0xD505,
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
        0x110B,
        "motor_ntc_model",
        "电机参数",
        "NTC 型号",
        "",
        0.,
        4.,
        Integer,
    );
    add(
        0x1301,
        "encoder_model",
        "编码器",
        "型号",
        "",
        1.,
        2.,
        Integer,
    );
    add(
        0x1302,
        "encoder_baud",
        "编码器",
        "编码器波特率",
        "bps",
        9600.,
        6250000.,
        Integer,
    );
    if config["encoder_motor_bits"].as_u64().unwrap_or(0) > 0 {
        add(
            0x1303,
            "encoder_motor_bits",
            "编码器",
            "电机轴位数",
            "bit",
            1.,
            24.,
            Integer,
        );
    }
    if config["encoder_output_bits"].as_u64().unwrap_or(0) > 0 {
        add(
            0x1304,
            "encoder_output_bits",
            "编码器",
            "输出轴位数",
            "bit",
            1.,
            24.,
            Integer,
        );
    }
    add(
        0x1401,
        "torque_sensor_model",
        "力矩传感器",
        "力矩传感器型号",
        "",
        1.,
        rt_shared::model::status::TORQUE_SENSOR_MODELS.len() as f64,
        Integer,
    );
    add(
        0x1402,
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
    if values["velocityEnabled"] == true && (mode(1) || pp || pv || mode(7)) {
        add(
            0x4401,
            "loop_dividers.velocity",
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
            0x4501,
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
            0x4301,
            "loop_dividers.pd",
            "PD 环",
            outer_divider_label,
            "",
            1.,
            max_divider,
            Integer,
        );
    }
    if config["torque"]["controller"]["configured"] == true {
        add(
            0x4201,
            "loop_dividers.torque",
            "力矩环",
            "控制任务分频系数",
            "",
            1.,
            max_divider,
            Integer,
        );
    }
    if pp || pv || pt {
        add(
            0xB104,
            "profile.smoothing_us",
            "状态机",
            "平滑时间",
            "ms",
            0.,
            2147483.,
            Milliseconds,
        );
    }
    if pp {
        add(
            0xB10E,
            "profile.velocity_limit",
            "状态机",
            "速度限幅",
            "rad/s",
            0.000001,
            max_velocity,
            Float,
        );
        add(
            0xB108,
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
            0xB105,
            "profile.acceleration",
            "状态机",
            "加速度",
            "rad/s²",
            0.000001,
            1e6,
            Float,
        );
        add(
            0xB106,
            "profile.deceleration",
            "状态机",
            "减速度",
            "rad/s²",
            0.000001,
            1e6,
            Float,
        );
        add(
            0xB109,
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
            0xB107,
            "profile.effort_slope",
            "状态机",
            "力矩斜率",
            if measured { "N·m/s" } else { "A/s" },
            0.000001,
            1e6,
            Float,
        );
        add(
            0xB10A,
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
            0xB10B,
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
        add_custom(
            0xB10C,
            "状态机",
            "回零方法",
            "",
            config["profile"]["homing_method"].as_f64().unwrap_or(37.),
            37.,
            37.,
            CustomInteger,
            false,
        );
        add(
            0xB10D,
            "profile.home_offset",
            "状态机",
            "回零偏置",
            "rad",
            -1e9,
            1e9,
            Float,
        );
    }
    if config["phase_loss_enabled"] == true || has_fault("phase_loss") {
        add(
            0xD301,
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
    if config["bus_protection_enabled"] == true
        || has_fault("bus_undervoltage")
        || has_fault("bus_overvoltage")
    {
        if has_fault("bus_undervoltage") {
            add(
                0xD101,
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
                0xD102,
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
            0xD200,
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
            0xD203,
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
    if config["state_machine"].is_number() {
        add(
            0xB101,
            "state_machine",
            "状态机",
            "驱动状态机",
            "",
            0.,
            0.,
            Integer,
        );
    }
    if let Some(default_mode) = config["default_mode"].as_f64() {
        add_custom(
            0xB102,
            "状态机",
            "默认操作模式",
            "",
            default_mode,
            -128.,
            10.,
            CustomInteger,
            false,
        );
    }
    if pp || pv || pt {
        let shape = if config["profile"]["trapezoid_forced"] == true {
            0.
        } else {
            1.
        };
        add_custom(
            0xB103,
            "状态机",
            "轨迹规划",
            "",
            shape,
            0.,
            1.,
            CustomInteger,
            false,
        );
    }
    let sound_enabled = values["soundEnabled"] == true;
    for (prio_id, freq_id, idx, label, min_hz, max_hz) in [
        (0xA201, 0xA301, 1usize, "故障", 1., 50000.),
        (0xA202, 0xA302, 0usize, "通信", 1., 50000.),
        (0xA203, 0xA303, 3usize, "控制环", 1., 50000.),
        (0xA204, 0xA304, 2usize, "校准", 1., 50000.),
        (0xA205, 0xA305, 5usize, "温度采样", 1., 1000.),
        (0xA206, 0xA306, 4usize, "电机发声", 100., 2000.),
    ] {
        if idx == 4 && !sound_enabled {
            continue;
        }
        add(
            prio_id,
            &format!("task_priority[{idx}]"),
            "调度任务优先级",
            label,
            "",
            1.,
            15.,
            Uint8,
        );
        add(
            freq_id,
            &format!("task_period_us[{idx}]"),
            "调度任务频率",
            label,
            "Hz",
            min_hz,
            max_hz,
            FrequencyHz,
        );
    }
    if config["canfd_enabled"] == true {
        add(
            0xC101,
            "canfd_node_id",
            "CAN-FD",
            "节点 ID",
            "",
            1.,
            31.,
            Integer,
        );
        add(
            0xC102,
            "canfd_nominal_bps",
            "CAN-FD",
            "仲裁段速率",
            "bps",
            500000.,
            1000000.,
            Integer,
        );
        add(
            0xC103,
            "canfd_data_bps",
            "CAN-FD",
            "数据段速率",
            "bps",
            1000000.,
            5000000.,
            Integer,
        );
    }
    if (config["offset_fault_enabled"] == true || has_fault("phase_current_offset"))
        && let Some(tol) = config["adc_offset_tolerance"].as_f64()
    {
        add_custom(
            0xD601,
            "零偏保护",
            "零偏容差",
            "%",
            tol * 100.,
            0.,
            49.,
            CustomFloat,
            false,
        );
    }
    if has_fault("adc")
        && let Some(rail) = config["adc_rail"].as_f64()
    {
        add_custom(
            0xD602,
            "ADC 采样",
            "ADC 量程边界",
            "%",
            rail * 100.,
            0.001,
            10.,
            CustomFloat,
            false,
        );
    }
    if has_fault("timing") {
        if config["foc_budget_us"].as_u64().unwrap_or(0) > 0
            && let Some(margin) = config["foc_margin_percent"].as_f64()
        {
            add_custom(
                0xD603,
                "时序保护",
                "FOC 中断裕量",
                "%",
                margin,
                0.,
                90.,
                CustomFloat,
                true,
            );
        }
        let sample_us = config["sample_period_us"].as_f64().unwrap_or(0.);
        if sample_us > 0.
            && let Some(limit_us) = config["control_interval_limit_us"].as_f64()
        {
            add_custom(
                0xD604,
                "时序保护",
                "FOC 中断最大间隔",
                "%",
                (100. * limit_us / sample_us).clamp(100., 200.),
                100.,
                200.,
                CustomFloat,
                true,
            );
        }
    }
    rows.extend(custom_rows);
    for entry in crate::deployment::fault_limits::sdo_entries(config) {
        use crate::deployment::fault_limits::SdoEncoding as SE;
        let enc = match entry.encoding {
            SE::Float => Float,
            SE::Double => Double,
            SE::Integer => Integer,
            SE::Milliseconds => Milliseconds,
            SE::Seconds => Seconds,
            SE::Squared => Squared,
            SE::Degrees => Degrees,
        };
        push_field(
            &mut rows,
            config,
            u32::from(entry.sdo_id),
            &entry.c_path,
            entry.group,
            entry.label,
            entry.unit,
            entry.min,
            entry.max,
            enc,
            entry.requires_reboot,
        );
    }
    rows
}

pub(crate) fn preview(values: &Value) -> Vec<Value> {
    fields(values).into_iter().map(|f| json!({
        "sdoId":f.id,
        "group":f.group,"label":f.name,"unit":f.unit,"value":f.value,"min":f.min,"max":f.max,
        "integer":matches!(f.encoding,Encoding::Integer | Encoding::Uint8 | Encoding::CustomInteger),
        "writable":false,"preview":true,
        "requiresDisabled":true,"requiresReboot":f.requires_reboot
    })).collect()
}

pub(super) fn header(values: &Value) -> Result<String, String> {
    let fields = fields(values);
    let mut source = String::from(
        "static float runtime_sdo_value(const DriveConfig *config, uint32_t id) {\n    switch (id) {\n",
    );
    for f in &fields {
        if matches!(f.encoding, Encoding::CustomFloat | Encoding::CustomInteger) {
            continue;
        }
        let expr = match f.encoding {
            Encoding::Float => format!("config->{}", f.path),
            Encoding::Double => format!("(float)config->{}", f.path),
            Encoding::Integer | Encoding::Uint8 => format!("(float)config->{}", f.path),
            Encoding::Milliseconds => format!("(float)config->{} * 0.001f", f.path),
            Encoding::Seconds => format!("(float)config->{} * 1.0e-6f", f.path),
            Encoding::Milliohm => format!("config->{} * 1000.0f", f.path),
            Encoding::Kiloohm => format!("config->{} * 1.0e-3f", f.path),
            Encoding::Microhenry => format!("config->{} * 1000000.0f", f.path),
            Encoding::FrequencyHz => {
                format!(
                    "config->{} ? 1000000.0f / (float)config->{} : 0.0f",
                    f.path, f.path
                )
            }
            Encoding::Squared => format!("sqrtf((float)config->{})", f.path),
            Encoding::Degrees => format!("config->{} * 57.29577951308232f", f.path),
            Encoding::CustomFloat | Encoding::CustomInteger => unreachable!(),
        };
        writeln!(source, "    case 0x{:04X}: return {expr};", f.id).unwrap();
    }
    source.push_str("    default: return NAN;\n    }\n}\n\nstatic void runtime_sdo_assign(DriveConfig *config, uint32_t id, float value) {\n    switch (id) {\n");
    for f in &fields {
        if matches!(f.encoding, Encoding::CustomFloat | Encoding::CustomInteger) {
            continue;
        }
        let rhs = match f.encoding {
            Encoding::Float => "value".to_owned(),
            Encoding::Double => "(double)value".to_owned(),
            Encoding::Integer => "(uint32_t)roundf(value)".to_owned(),
            Encoding::Uint8 => "(uint8_t)roundf(value)".to_owned(),
            Encoding::Milliseconds => "(uint32_t)roundf(value * 1000.0f)".to_owned(),
            Encoding::Seconds => "(uint32_t)roundf(value * 1000000.0f)".to_owned(),
            Encoding::Milliohm => "value * 1.0e-3f".to_owned(),
            Encoding::Kiloohm => "value * 1000.0f".to_owned(),
            Encoding::Microhenry => "value * 1.0e-6f".to_owned(),
            Encoding::FrequencyHz => "(uint32_t)roundf(1000000.0f / value)".to_owned(),
            Encoding::Squared => "(double)value * (double)value".to_owned(),
            Encoding::Degrees => "value * 0.017453292519943295f".to_owned(),
            Encoding::CustomFloat | Encoding::CustomInteger => unreachable!(),
        };
        writeln!(
            source,
            "    case 0x{:04X}: config->{} = {rhs}; break;",
            f.id, f.path
        )
        .unwrap();
    }
    source.push_str("    default: break;\n    }\n}\n\nstatic void runtime_sdo_init(SdoService *sdo, const DriveConfig *limits) {\n");
    for f in &fields {
        if !f.min.is_finite()
            || !f.max.is_finite()
            || f.min > f.max
            || (f.value as f32) < f.min as f32
            || (f.value as f32) > f.max as f32
            || !f.value.is_finite()
            || f.name.len() >= 48
            || f.group.len() >= 48
            || f.unit.len() >= 16
        {
            return Err(format!(
                "{} · {} 的默认值 {} 超出运行参数范围 [{}, {}]",
                f.group, f.name, f.value, f.min, f.max
            ));
        }
        let is_int = matches!(
            f.encoding,
            Encoding::Integer | Encoding::Uint8 | Encoding::CustomInteger
        );
        let flags = match (is_int, f.requires_reboot) {
            (true, true) => "SDO_FLAG_DISABLED | SDO_FLAG_INTEGER | SDO_FLAG_REBOOT",
            (true, false) => "SDO_FLAG_DISABLED | SDO_FLAG_INTEGER",
            (false, true) => "SDO_FLAG_DISABLED | SDO_FLAG_REBOOT",
            (false, false) => "SDO_FLAG_DISABLED",
        };
        writeln!(source,"    add(sdo, limits, 0x{:04X}, SDO_TYPE_FLOAT32, {flags},\n        \"{}\", \"{}\", \"{}\", {:.9e}f, {:.9e}f);",f.id,f.group,f.name,f.unit,f.min,f.max).unwrap();
    }
    source.push_str("}\n");
    Ok(source)
}
