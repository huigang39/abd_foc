use super::*;
use std::f64::consts::{PI, TAU};

#[derive(Default)]
struct Catalog(Vec<Value>);

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

impl Catalog {
    fn add(&mut self, id: u32, group: &str, label: &str, unit: &str, value: f64, lo: f64, hi: f64) {
        if !value.is_finite() {
            return;
        }
        self.0.push(json!({
            "storage":id,
            "group":group,"label":label,"unit":unit,"value":value,"min":lo,"max":hi,
            "writable":false,"preview":true
        }));
    }

    fn boolean(&mut self, id: u32, group: &str, label: &str, value: &Value) {
        let Some(enabled) = value.as_bool() else {
            return;
        };
        self.0.push(json!({
            "storage":id,
            "group":group,"label":label,"value":u8::from(enabled),"type":"bool",
            "options":{"0":"关闭","1":"开启"},"writable":false,"preview":true
        }));
    }

    fn fields(
        &mut self,
        source: &Value,
        group: &str,
        fields: &[(u32, &str, &str, &str, f64, f64)],
    ) {
        for &(id, key, name, unit, min, max) in fields {
            self.add(id, group, name, unit, number(&source[key]), min, max);
        }
    }
}

pub(crate) fn runtime_preview(project: &Value) -> Vec<Value> {
    let Ok(values) = crate::generator::foc::configuration(project) else {
        return Vec::new();
    };
    from_foc(&values)
}

pub(super) fn from_foc(values: &Value) -> Vec<Value> {
    let config = &values["config"];
    let mut rows = Catalog(crate::generator::foc::runtime_parameters::preview(values));
    for row in &mut rows.0 {
        match row["storage"].as_u64() {
            Some(0x700E | 0x710A) => {
                for (id, _, label) in actuator_model::status::NTC_MODELS {
                    row["options"][id.to_string()] = json!(label);
                }
            }
            Some(0x6108) => {
                for (id, _, label) in actuator_model::status::TORQUE_SENSOR_MODELS {
                    row["options"][id.to_string()] = json!(label);
                }
            }
            Some(0x6009 | 0x4304 | 0x4004 | 0x4204) => {
                let max_div = row["max"].as_f64().unwrap_or(65535.0).floor().max(1.0) as u64;
                let cur = row["value"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v >= 1.0 && v.fract() == 0.0)
                    .map(|v| v as u64);
                let mut divs: Vec<u64> = [1u64, 2, 4, 5, 8, 10, 20]
                    .into_iter()
                    .filter(|&d| d <= max_div)
                    .collect();
                if let Some(c) = cur
                    && !divs.contains(&c)
                {
                    divs.push(c);
                    divs.sort_unstable();
                }
                if divs.is_empty() {
                    divs.push(1);
                }
                let mut opts = serde_json::Map::new();
                for d in divs {
                    opts.insert(d.to_string(), json!(d.to_string()));
                }
                row["options"] = Value::Object(opts);
            }
            _ => {}
        }
    }
    let dt = number(&config["sample_period_us"]);
    let current_dt = dt * number(&config["current_divider"]);
    let current = &config["current"];
    let torque = &config["torque"];
    let control_us = number(&config["task_period_us"][3]);
    if number(&config["phase_scale_a"]) > 0.
        && number(&config["board_shunt_ohm"]) > 0.
        && number(&config["board_amp_gain"]) > 0.
    {
        rows.add(
            0x7103,
            "电流采样",
            "采样电阻",
            "Ω",
            number(&config["board_shunt_ohm"]),
            1e-7,
            100.,
        );
        if let Some(last) = rows.0.last_mut() {
            last["requiresDisabled"] = json!(true);
            last["requiresReboot"] = json!(true);
        }
        if config["board_gain_fixed"] != true {
            rows.add(
                0x7104,
                "电流采样",
                "电流运放增益",
                "倍",
                number(&config["board_amp_gain"]),
                0.001,
                10000.,
            );
            if let Some(last) = rows.0.last_mut() {
                last["requiresDisabled"] = json!(true);
                last["requiresReboot"] = json!(true);
            }
        }
        rows.add(
            0x7105,
            "电流采样",
            "相电流满量程",
            "A",
            number(&config["phase_scale_a"]),
            0.001,
            1e6,
        );
        if let Some(last) = rows.0.last_mut() {
            last["requiresDisabled"] = json!(true);
            last["requiresReboot"] = json!(true);
        }
    }
    let sample_ms = number(&config["sample_period_us"]) * 0.001;
    rows.add(
        0x7107,
        "电流采样",
        "零偏采样时长",
        "ms",
        number(&config["offset_samples"]) * sample_ms,
        0.001,
        65536. * sample_ms,
    );
    if let Some(last) = rows.0.last_mut() {
        last["requiresDisabled"] = json!(true);
        last["requiresReboot"] = json!(true);
    }
    rows.boolean(
        0x7109,
        "电流采样",
        "每次使能前采集零偏",
        &config["offset_on_enable"],
    );
    let headroom = 0.5 - number(&config["adc_offset_tolerance"]) - number(&config["adc_rail"]);
    let capacity = config["adc_current_scale_a"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| number(v) * headroom)
        .fold(f64::INFINITY, f64::min);
    for (id, key, group) in [
        (0x7001, "actuator_peak_current_a", "执行器"),
        (0x7101, "board_peak_current_a", "驱动板"),
    ] {
        let peak = number(&config[key]);
        if peak > 0. {
            rows.add(id, group, "峰值电流", "A", peak, 0.001, peak.max(capacity));
        }
    }
    rows.add(
        0x1001,
        "电流环",
        "带宽",
        "Hz",
        number(&current["kp_d"]) / (TAU * number(&current["inductance_d_h"])),
        0.001,
        500000. / current_dt,
    );
    rows.boolean(0x1002, "电流环", "电压前馈", &current["feedforward"]);
    rows.add(
        0x1003,
        "电流环",
        "角度延迟补偿",
        "周期",
        number(&current["angle_delay_cycles"]),
        0.,
        100.,
    );
    rows.add(
        0x2001,
        "调制器",
        "最大占空比",
        "",
        number(&config["modulation"]["duty_max"]),
        0.,
        1.,
    );
    let measured = config["torque_calibration"]["count"].as_u64().unwrap_or(0) > 0;
    let effort = if measured { "N·m" } else { "A" };
    let modes = config["supported_modes"].as_u64().unwrap_or(0);
    if modes & ((1 << 3) | (1 << 7)) != 0 {
        rows.add(
            0x4201,
            "位置环",
            "Kp",
            "1/s",
            number(&config["position"]["kp"]),
            0.,
            1000.,
        );
    }
    if config["pd_enabled"] == true {
        let base = if measured { 0x4310 } else { 0x4300 };
        rows.add(
            base + 1,
            "PD 环",
            "Kp",
            &format!("{effort}/rad"),
            number(&config["pd_kp"]),
            0.,
            1000.,
        );
        rows.add(
            base + 2,
            "PD 环",
            "Kd",
            &format!("{effort}/(rad/s)"),
            number(&config["pd_kd"]),
            0.,
            1000.,
        );
    }
    if values["speedEnabled"] == true {
        let (id, name) = if values["capabilities"]["speed"]["method"] == "difference" {
            (0x3002, "滤波截止频率")
        } else {
            (0x3001, "锁相环带宽")
        };
        rows.add(
            id,
            "速度环",
            name,
            "Hz",
            number(&config["speed_observer"]["bandwidth_hz"]),
            0.001,
            500000. / control_us,
        );
        let base = if measured { 0x4010 } else { 0x4000 };
        rows.add(
            base + 1,
            "速度环",
            "Kp",
            &format!("{effort}/(rad/s)"),
            number(&config["speed"]["kp"]),
            0.,
            1000.,
        );
        rows.add(
            base + 2,
            "速度环",
            "Ki",
            &format!("{effort}/rad"),
            number(&config["speed"]["ki"]),
            0.,
            1000.,
        );
    }
    if config["overspeed_enabled"] == true {
        rows.add(
            0x7201,
            "安全保护",
            "超速保护阈值",
            "rad/s",
            number(&config["overspeed_limit_rad_s"]),
            0.1,
            10000.,
        );
        rows.add(
            0x7202,
            "安全保护",
            "超速触发时间",
            "ms",
            number(&config["overspeed_duration_us"]) / 1000.,
            1.,
            10000.,
        );
    }
    if config["oscillation_enabled"] == true {
        rows.add(
            0x7203,
            "安全保护",
            "振荡电流阈值",
            "A",
            number(&config["oscillation_amplitude_a"]),
            0.1,
            capacity.max(0.1),
        );
        rows.add(
            0x7204,
            "安全保护",
            "振荡触发周数",
            "",
            number(&config["oscillation_cycles"]),
            2.,
            32.,
        );
        rows.add(
            0x7205,
            "安全保护",
            "振荡检测窗口",
            "ms",
            number(&config["oscillation_window_us"]) / 1000.,
            20.,
            10000.,
        );
    }
    let temp_period = config["task_period_us"]
        .as_array()
        .and_then(|a| a.last())
        .map(number)
        .unwrap_or(f64::NAN);
    for (id, key, name) in [
        (0x6301, "motor_temperature_filter_us", "电机"),
        (0x6302, "inverter_temperature_filter_us", "驱动板"),
    ] {
        let us = number(&config[key]);
        if us > 0. {
            rows.add(
                id,
                "温度低通滤波器",
                name,
                "Hz",
                1e6 / (TAU * us),
                0.001,
                450000. / temp_period,
            );
        }
    }
    calibration(&mut rows, config);
    observers(&mut rows, config, dt, current_dt, capacity);
    torque_parameters(&mut rows, config, torque, control_us);
    crate::sdo::order_preview(rows.0)
}

fn calibration(rows: &mut Catalog, c: &Value) {
    let current = number(&c["current"]["current_limit_a"]);
    let speed = number(&c["open_loop"]["speed_limit_rad_s"]);
    if c["calibration_enabled"] == true {
        let scale = 3. * PI / (number(&c["pole_pairs"]) * number(&c["ratio"]));
        rows.add(
            0x5001,
            "电角度零位校准",
            "强拖电流",
            "A",
            number(&c["calibration_current_a"]),
            0.001,
            current,
        );
        rows.add(
            0x5002,
            "电角度零位校准",
            "开环强拖峰值速度",
            "rad/s",
            scale / number(&c["calibration"]["sweep_s"]),
            scale / 30.,
            (scale / 0.01).min(speed),
        );
    }
    if c["encoder_calibration_enabled"] == true {
        let name = if c["encoder_calibration_observer"] == 0 {
            "强拖电流"
        } else {
            "电流限幅"
        };
        rows.fields(
            c,
            "编码器标定",
            &[
                (
                    0x5011,
                    "encoder_calibration_current_a",
                    name,
                    "A",
                    0.001,
                    current,
                ),
                (
                    0x5012,
                    "encoder_calibration_speed_rad_s",
                    "标定速度",
                    "rad/s",
                    0.001,
                    speed,
                ),
            ],
        );
    }
    if c["friction_identification_enabled"] == true {
        let f = &c["friction_identification"];
        rows.fields(
            f,
            "摩擦辨识",
            &[
                (0x5021, "current_a", "电流限幅", "A", 0.01, current),
                (0x5022, "speed_rad_s", "最高速度", "rad/s", 0.02, speed),
            ],
        );
        rows.fields(
            &json!({"heat_limit":0., "heat_rate":0.18}),
            "摩擦辨识",
            &[
                (
                    0x5025,
                    "heat_limit",
                    "预热 Id 上限",
                    "A",
                    0.,
                    current.min(22.),
                ),
                (0x5026, "heat_rate", "目标温升率", "°C/s", 0.04, 0.45),
            ],
        );
        rows.fields(
            f,
            "摩擦辨识速度环",
            &[
                (0x5023, "speed_kp", "Kp", "A·s/rad", 0.01, 200.),
                (0x5024, "speed_ki", "Ki", "A/rad", 0., 200.),
            ],
        );
    }
    if c["torque_ripple_identification_enabled"] == true {
        rows.fields(
            &c["torque_ripple_identification"],
            "负载力矩倍频辨识",
            &[
                (0x5031, "current_a", "电流限幅", "A", 0.01, current),
                (0x5032, "speed_rad_s", "辨识速度", "rad/s", 0.01, speed),
                (0x5033, "speed_kp", "Kp", "N·m·s/rad", 0.01, 200.),
                (0x5034, "speed_ki", "Ki", "N·m/rad", 0.01, 200.),
            ],
        );
    }
    if c["torque"]["zero_enabled"] == true {
        rows.fields(
            &c["torque"]["zero"],
            "力矩标零速度环",
            &[
                (0x5041, "speed_kp", "Kp", "N·m·s/rad", 0.01, 200.),
                (0x5042, "speed_ki", "Ki", "N·m/rad", 0., 200.),
            ],
        );
    }
}

fn observers(rows: &mut Catalog, c: &Value, dt: f64, current_dt: f64, capacity: f64) {
    let max_hz = 250000. / (TAU * dt);
    if c["flux_observer_enabled"] == true {
        rows.fields(
            &c["flux_observer"],
            "磁链观测器",
            &[(
                0x6802,
                "pll_bandwidth_hz",
                "磁链锁相环带宽",
                "Hz",
                0.001,
                max_hz,
            )],
        );
    }
    if c["sliding_mode_observer_enabled"] == true {
        let obs = &c["sliding_mode_observer"];
        rows.fields(
            obs,
            "滑模观测器",
            &[
                (
                    0x6901,
                    "gain_v",
                    "滑模注入幅值",
                    "V",
                    number(&obs["signal_floor_v"]),
                    10000.,
                ),
                (
                    0x6904,
                    "pll_bandwidth_hz",
                    "滑模锁相环带宽",
                    "Hz",
                    0.001,
                    max_hz,
                ),
            ],
        );
    }
    let sensor = &c["sensorless"];
    if number(&sensor["source"]) > 0. {
        let lo = if c["flux_observer_enabled"] == true {
            1.
        } else {
            2.
        };
        let hi = if c["sliding_mode_observer_enabled"] == true {
            2.
        } else {
            1.
        };
        rows.fields(
            sensor,
            "无感",
            &[
                (0x6601, "startup", "零速启动", "", 0., 1.),
                (0x6602, "source", "观测器", "", lo, hi),
                (0x6603, "current_a", "强拖电流", "A", 0.001, capacity),
            ],
        );
        rows.add(
            0x6604,
            "无感",
            "切换电频率",
            "Hz",
            number(&sensor["switch_rad_s"]) / TAU,
            2.,
            1000.,
        );
        rows.add(
            0x6605,
            "无感",
            "启动加速度",
            "Hz/s",
            number(&sensor["acceleration_rad_s2"]) / TAU,
            0.01,
            1000.,
        );
        rows.add(
            0x6606,
            "无感",
            "切换时长",
            "ms",
            number(&sensor["blend_s"]) * 1000.,
            100.,
            5000.,
        );
        rows.fields(
            &sensor["hfi"],
            "无感",
            &[
                (
                    0x6607,
                    "frequency_hz",
                    "注入频率",
                    "Hz",
                    500.,
                    500000. / current_dt,
                ),
                (0x6608, "voltage_v", "注入电压", "V", 0.01, 6.),
                (
                    0x6609,
                    "polarity_current_a",
                    "极性检测电流",
                    "A",
                    0.01,
                    capacity,
                ),
            ],
        );
    }
}

fn torque_parameters(rows: &mut Catalog, c: &Value, t: &Value, control_us: f64) {
    let controller = &t["controller"];
    if controller["configured"] == true {
        rows.boolean(0x6000, "力矩环", "力矩闭环", &controller["enabled"]);
        rows.fields(
            controller,
            "力矩环",
            &[
                (0x6001, "kt", "Kt", "", 0., 1000.),
                (0x6002, "ks", "Ks", "s", 0., 100.),
                (0x6003, "kv", "Kv", "N·m/(rad/s)", 0., 1000.),
                (0x6004, "reference_cutoff_hz", "指令低通", "Hz", 0., 200.),
                (0x6005, "slew_nm_s", "指令变化率", "N·m/s", 0., 1000.),
                (0x6006, "measurement_cutoff_hz", "测量低通", "Hz", 0., 450.),
                (0x6007, "rate_cutoff_hz", "微分低通", "Hz", 0., 450.),
            ],
        );
    }
    if controller["configured"] == true
        || c["torque_calibration"]["count"].as_u64().unwrap_or(0) > 0
    {
        rows.fields(
            controller,
            "力矩环",
            &[(0x6008, "limit_nm", "力矩限幅", "N·m", 0., 1e6)],
        );
    }
    let sensor = t["sensor_enabled"] == true;
    if sensor {
        rows.fields(
            t,
            "力矩传感器",
            &[(0x6101, "sensor_gain", "增益系数", "", -1000., 1000.)],
        );
        if number(&t["zero"]["output_step_rad"]) > 0. {
            rows.0.push(json!({
                "storage":0x6103, "group":"力矩传感器", "label":"上报补偿",
                "value":t["residual"]["mode"], "min":0, "max":2, "integer":true,
                "options":{"0":"关闭","1":"残余力矩记忆","2":"动态滞回"},
                "writable":false, "preview":true
            }));
            rows.fields(
                &t["residual"]["model"],
                "力矩传感器",
                &[
                    (0x6104, "positive_nm", "正向残余", "N·m", -1e6, 1e6),
                    (0x6105, "stiffness_nm_rad", "辨识刚度", "N·m/rad", 0., 1e6),
                ],
            );
            rows.fields(
                &t["residual"],
                "力矩传感器",
                &[(0x6107, "noise_nm", "上报零点噪声带", "N·m", 0., 0.1)],
            );
        }
        if t["vibration_damping"]["configured"] == true {
            rows.fields(
                &t["vibration_damping"],
                "振动抑制",
                &[
                    (0x6a01, "gain", "力矩比例增益", "", 0., 10.),
                    (0x6a02, "rate_gain", "力矩微分阻尼", "s", 0., 0.05),
                    (
                        0x6a03,
                        "velocity_gain",
                        "电机轴交流速度阻尼",
                        "N·m·s/rad",
                        0.,
                        200.,
                    ),
                    (0x6a04, "highpass_hz", "高通滤波截止频率", "Hz", 0.1, 20.),
                    (0x6a05, "lowpass_hz", "低通滤波截止频率", "Hz", 5., 200.),
                    (0x6a06, "limit_nm", "力矩限幅", "N·m", 0., 30.),
                ],
            );
        }
    }
    let sensor_period = number(&t["sensor_period_us"]);
    if number(&t["dob"]["inertia_output_kg_m2"]) > 0. {
        rows.add(
            0x7002,
            "执行器",
            "转子转动惯量",
            "kg·m²",
            number(&t["dob"]["inertia_output_kg_m2"]) / number(&c["ratio"]).powi(2),
            1e-10,
            1e6,
        );
        let dt = sensor_period
            .max(control_us * number(&c["loop_dividers"]["torque"]))
            .max(1.);
        rows.fields(
            &t["dob"],
            "负载力矩扰动观测器",
            &[
                (0x6701, "gain", "增益", "", 0., 1.),
                (0x6702, "cutoff_hz", "截止频率", "Hz", 0.001, 99000. / dt),
                (0x6703, "limit_nm", "力矩限幅", "N·m", 1e-6, 1e6),
                (0x6704, "slew_nm_s", "变化率限幅", "N·m/s", 0., 1000.),
            ],
        );
    }
    if c["friction_configured"] == true {
        rows.fields(
            &t["friction"],
            "摩擦补偿",
            &[
                (0x6201, "gain", "增益", "", 0., 2.),
                (0x6205, "limit_a", "电流限幅", "A", 1e-6, 1e6),
                (0x620a, "sigma0_a_rad", "LuGre 刚度", "A/rad", 0., 1e6),
                (0x620b, "sigma1_a_s_rad", "LuGre 阻尼", "A·s/rad", 0., 1e6),
            ],
        );
    }
    if c["harmonic_configured"] == true {
        rows.fields(
            &t["harmonic"],
            "负载力矩倍频补偿",
            &[
                (0x6501, "gain", "增益", "", 0., 2.),
                (0x6502, "limit_nm", "力矩限幅", "N·m", 1e-6, 1e6),
            ],
        );
    }
    if sensor
        || c["friction_configured"] == true
        || c["friction_identification_enabled"] == true
        || number(&t["friction"]["gain"]) > 0.
    {
        rows.fields(
            t,
            "力矩环",
            &[
                (
                    0x6402,
                    "velocity_cutoff_hz",
                    "电机轴速度低通",
                    "Hz",
                    1.,
                    200.,
                ),
                (
                    0x6403,
                    "output_velocity_cutoff_hz",
                    "输出轴速度低通",
                    "Hz",
                    0.,
                    200.,
                ),
            ],
        );
    }
    let filter = &t["filter"];
    if number(&filter["cutoff_hz"]) > 0. {
        rows.fields(
            filter,
            "负载力矩低通滤波器",
            &[(
                0x6401,
                "cutoff_hz",
                "截止频率",
                "Hz",
                0.001,
                450000. / sensor_period.max(control_us).max(1.),
            )],
        );
    }
    if t["tracking_filter_configured"] == true {
        rows.fields(
            filter,
            "负载力矩动态陷波器",
            &[(0x6411, "tracking_q", "Q", "", 0.1, 1000.)],
        );
        for (idx, order) in filter["motor_orders"]
            .as_array()
            .into_iter()
            .flatten()
            .take(8)
            .enumerate()
        {
            rows.add(
                0x6412 + idx as u32,
                "负载力矩动态陷波器",
                &format!("倍频 {}", idx + 1),
                "",
                number(order),
                0.,
                1000.,
            );
        }
    }
}
