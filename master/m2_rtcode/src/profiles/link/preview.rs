use super::*;
use std::f64::consts::{PI, TAU};

#[derive(Default)]
struct Catalog(Vec<Value>);

use rt_shared::divider_options_and_notes;

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

impl Catalog {
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, id: u32, group: &str, label: &str, unit: &str, value: f64, lo: f64, hi: f64) {
        if !value.is_finite() {
            return;
        }
        self.0.push(json!({
            "sdoId":id,
            "group":group,"label":label,"unit":unit,"value":value,"min":lo,"max":hi,
            "writable":false,"preview":true
        }));
    }

    fn boolean(&mut self, id: u32, group: &str, label: &str, value: &Value) {
        let Some(enabled) = value.as_bool() else {
            return;
        };
        self.0.push(json!({
            "sdoId":id,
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
    let control_us = number(&config["task_period_us"][3]);
    let ctrl_hz = if control_us.is_finite() && control_us > 0.0 {
        1e6 / control_us
    } else {
        f64::NAN
    };
    let torque_div = number(&config["loop_dividers"]["torque"]);
    let torque_hz = if config["torque"]["controller"]["configured"] == true {
        ctrl_hz
            / if torque_div.is_finite() && torque_div >= 1.0 {
                torque_div
            } else {
                1.0
            }
    } else {
        ctrl_hz
    };
    let velocity_div = number(&config["loop_dividers"]["velocity"]);
    let velocity_hz = torque_hz
        / if velocity_div.is_finite() && velocity_div >= 1.0 {
            velocity_div
        } else {
            1.0
        };
    let hpm = config["board_hardware_profile"].as_u64() == Some(1);
    let mut rows = Catalog(crate::generator::foc::runtime_sdo::preview(values));
    for row in &mut rows.0 {
        match row["sdoId"].as_u64() {
            Some(0x110B) => {
                row["options"]["0"] = json!("未接");
                for (id, _, label) in rt_shared::model::status::NTC_MODELS {
                    row["options"][id.to_string()] = json!(label);
                }
            }
            Some(0x2301) => {
                for (id, _, label) in rt_shared::model::status::NTC_MODELS {
                    row["options"][id.to_string()] = json!(label);
                }
            }
            Some(0x1301) => {
                row["options"] = json!({"1":"弓望","2":"金刚"});
            }
            Some(0x1401) => {
                for (id, _, label) in rt_shared::model::status::TORQUE_SENSOR_MODELS {
                    row["options"][id.to_string()] = json!(label);
                }
            }
            Some(0xB102) => {
                let modes = config["supported_modes"].as_u64().unwrap_or(0);
                let mut opts = serde_json::Map::new();
                let mut notes = serde_json::Map::new();
                opts.insert("0".into(), json!("等待主站指定"));
                for (bit, code, label, note) in [
                    (3u32, 1i32, "PP", "轮廓位置"),
                    (4, 3, "PV", "轮廓速度"),
                    (5, 4, "PT", "轮廓力矩"),
                    (6, 6, "HM", "回零"),
                    (7, 8, "CSP", "周期同步位置"),
                    (1, 9, "CSV", "周期同步速度"),
                    (0, 10, "CST", "周期同步力矩"),
                    (2, -128, "PD", "力位混合"),
                    (8, -124, "ASC", "主动短路制动"),
                ] {
                    if modes & (1u64 << bit) != 0 {
                        opts.insert(code.to_string(), json!(label));
                        notes.insert(code.to_string(), json!(note));
                    }
                }
                row["options"] = Value::Object(opts);
                if !notes.is_empty() {
                    row["optionNotes"] = Value::Object(notes);
                }
            }
            Some(0xB103) => {
                row["options"] = json!({"0":"梯形规划","1":"S 型规划"});
            }
            Some(0xB101) => {
                row["options"] = json!({"0":"CiA 402"});
            }
            Some(0xB10C) => {
                row["options"] = json!({"37":"37"});
                row["optionNotes"] = json!({"37":"当前位置设零"});
            }
            Some(0x2501) => {
                row["options"] = if hpm {
                    json!({"0":"分立驱动"})
                } else {
                    json!({"0":"分立驱动","1":"DRV8353"})
                };
            }
            Some(0x2502 | 0x2504) => {
                row["options"] = json!({
                    "50":"50 mA","100":"100 mA","150":"150 mA","300":"300 mA","350":"350 mA",
                    "400":"400 mA","450":"450 mA","550":"550 mA","600":"600 mA","650":"650 mA",
                    "700":"700 mA","850":"850 mA","900":"900 mA","950":"950 mA","1000":"1000 mA"
                });
            }
            Some(0x2503 | 0x2505) => {
                row["options"] = json!({
                    "100":"100 mA","200":"200 mA","300":"300 mA","600":"600 mA","700":"700 mA",
                    "800":"800 mA","900":"900 mA","1100":"1100 mA","1200":"1200 mA","1300":"1300 mA",
                    "1400":"1400 mA","1700":"1700 mA","1800":"1800 mA","1900":"1900 mA","2000":"2000 mA"
                });
            }
            Some(0x2506) => {
                row["options"] = json!({"50":"50 ns","100":"100 ns","200":"200 ns","400":"400 ns"});
            }
            Some(0x2507) => {
                row["options"] = json!({
                    "60":"60 mV","70":"70 mV","80":"80 mV","90":"90 mV","100":"100 mV",
                    "200":"200 mV","300":"300 mV","400":"400 mV","500":"500 mV","600":"600 mV",
                    "700":"700 mV","800":"800 mV","900":"900 mV","1000":"1000 mV","1500":"1500 mV",
                    "2000":"2000 mV"
                });
            }
            Some(0x2508) => {
                row["options"] = json!({"1":"1 μs","2":"2 μs","4":"4 μs","8":"8 μs"});
            }
            Some(0x2601) => {
                row["options"] = if hpm {
                    json!({"0":"UART0","4":"UART4"})
                } else {
                    json!({"2":"USART2","3":"USART3"})
                };
            }
            Some(0x2701) => {
                row["options"] = json!({"2":"USART2","3":"USART3"});
            }
            Some(0xA201..=0xA206) => {
                let mut opts = serde_json::Map::new();
                for p in 1..=15 {
                    opts.insert(p.to_string(), json!(format!("P{p}")));
                }
                row["options"] = Value::Object(opts);
            }
            Some(0xC102) => {
                row["options"] = json!({"500000":"500 kbps","1000000":"1 Mbps"});
            }
            Some(0xC103) => {
                row["options"] = json!({"1000000":"1 Mbps","2000000":"2 Mbps","4000000":"4 Mbps","5000000":"5 Mbps"});
            }
            Some(storage @ (0x4201 | 0x4301 | 0x4401 | 0x4501)) => {
                let max_div = row["max"].as_f64().unwrap_or(65535.0).floor().max(1.0) as u64;
                let cur = row["value"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v >= 1.0 && v.fract() == 0.0)
                    .map(|v| v as u64);
                let upstream_hz = match storage {
                    0x4201 => ctrl_hz,
                    0x4301 | 0x4401 => torque_hz,
                    0x4501 => velocity_hz,
                    _ => f64::NAN,
                };
                let (opts, notes) = divider_options_and_notes(upstream_hz, cur, 1.0, max_div);
                row["options"] = Value::Object(opts);
                if !notes.is_empty() {
                    row["optionNotes"] = Value::Object(notes);
                }
            }
            _ => {}
        }
    }
    let dt = number(&config["sample_period_us"]);
    let current_dt = dt * number(&config["current_divider"]);
    let current = &config["current"];
    let torque = &config["torque"];
    if number(&config["phase_scale_a"]) > 0.
        && number(&config["board_shunt_ohm"]) > 0.
        && number(&config["board_amp_gain"]) > 0.
    {
        rows.add(
            0x2103,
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
        rows.add(
            0x2104,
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
        rows.add(
            0x2105,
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
    rows.boolean(
        0x2106,
        "电流采样",
        "每次使能前采集零偏",
        &config["offset_on_enable"],
    );
    rows.add(
        0x2107,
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
        0x2108,
        "电流采样",
        "采集时开启 PWM",
        &config["offset_pwm_enabled"],
    );
    rows.add(
        0x2109,
        "电流采样",
        "PWM 占空比",
        "%",
        number(&config["offset_pwm_duty"]) * 100.,
        0.,
        100.,
    );
    if let Some(last) = rows.0.last_mut() {
        last["requiresDisabled"] = json!(true);
    }
    let headroom = 0.5 - number(&config["adc_offset_tolerance"]) - number(&config["adc_rail"]);
    let capacity = config["adc_current_scale_a"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| number(v) * headroom)
        .fold(f64::INFINITY, f64::min);
    for (id, key, group) in [
        (0x1108, "actuator_peak_current_a", "执行器"),
        (0x2102, "board_peak_current_a", "驱动板"),
    ] {
        let peak = number(&config[key]);
        if peak > 0. {
            rows.add(
                id,
                group,
                "峰值相电流",
                "A",
                peak,
                0.001,
                peak.max(capacity),
            );
        }
    }
    let curve_points = |obj: &Value, y_key: &str| -> Vec<Value> {
        let count = obj["count"].as_u64().unwrap_or(0) as usize;
        let xs = obj["current_a"].as_array();
        let ys = obj[y_key].as_array();
        match (xs, ys) {
            (Some(xs), Some(ys)) => (0..count.min(xs.len()).min(ys.len()))
                .filter_map(|i| Some(json!([xs[i].as_f64()?, ys[i].as_f64()?])))
                .collect(),
            _ => Vec::new(),
        }
    };
    for (id, label, obj, y_key) in [
        (
            0x1501u32,
            "电流力矩数据",
            &config["torque_calibration"],
            "torque_nm",
        ),
        (0x1601u32, "堵转数据", &config["stall_curve"], "duration_s"),
    ] {
        let pts = curve_points(obj, y_key);
        rows.0.push(json!({
            "sdoId": id,
            "group": label,
            "label": label,
            "unit": "组",
            "type": "curve",
            "value": pts.len() as f64,
            "points": pts,
            "min": 0.0,
            "max": 32.0,
            "writable": false,
            "requiresDisabled": true,
            "preview": true
        }));
    }
    let pwm_hz = {
        let configured = number(&config["board_pwm_hz"]);
        if configured.is_finite() && configured > 0.0 {
            configured
        } else if dt.is_finite() && dt > 0.0 {
            1e6 / dt
        } else {
            f64::NAN
        }
    };
    let cur_div = number(&config["current_divider"]);
    let cur_div_u64 =
        (cur_div.is_finite() && cur_div >= 1.0 && cur_div.fract() == 0.0).then_some(cur_div as u64);
    let (pwm_div_opts, pwm_div_notes) =
        divider_options_and_notes(pwm_hz, cur_div_u64, 1000.0, 65536);
    let mut pwm_div_row = json!({
        "sdoId":0x3101, "group":"电流环", "label":"PWM 分频系数", "unit":"",
        "value":cur_div, "min":1., "max":65536., "integer":true,
        "options":Value::Object(pwm_div_opts),
        "requiresDisabled":true, "requiresReboot":true, "writable":false, "preview":true
    });
    if !pwm_div_notes.is_empty() {
        pwm_div_row["optionNotes"] = Value::Object(pwm_div_notes);
    }
    rows.0.push(pwm_div_row);
    rows.add(
        0x3102,
        "电流环",
        "带宽",
        "Hz",
        number(&current["kp_d"]) / (TAU * number(&current["inductance_d_h"])),
        0.001,
        500000. / current_dt,
    );
    rows.boolean(0x3103, "电流环", "电压前馈", &current["feedforward"]);
    let sensorless_ready = number(&config["sensorless"]["source"]) > 0.
        && config["fault_enabled_mask"].as_u64().unwrap_or(0)
            & u64::from(crate::firmware_policy::SENSORLESS_INTERNAL_MASK)
            != 0;
    rows.0.push(json!({
        "sdoId":0x3104, "group":"电流环", "label":"电角度源", "unit":"",
        "value":number(&config["angle_source"]), "min":1., "max":if sensorless_ready { 2. } else { 1. }, "integer":true,
        "options":json!({"1":"有感","2":"无感"}),
        "requiresDisabled":!sensorless_ready, "requiresReboot":!sensorless_ready, "writable":false, "preview":true
    }));
    rows.add(
        0x3105,
        "电流环",
        "角度延迟补偿",
        "周期",
        number(&current["angle_delay_cycles"]),
        0.,
        100.,
    );
    rows.add(
        0x3106,
        "电流环",
        "死区补偿",
        "",
        number(&current["deadtime_compensation"]),
        0.,
        2.,
    );
    rows.0.push(json!({
        "sdoId":0x5101, "group":"调制器", "label":"调制方式", "unit":"",
        "value":number(&config["modulation"]["method"]), "min":0., "max":1., "integer":true,
        "options":{"0":"SVPWM","1":"SPWM"},
        "requiresDisabled":true, "writable":false, "preview":true
    }));
    rows.add(
        0x5102,
        "调制器",
        "最大占空比",
        "",
        number(&config["modulation"]["duty_max"]),
        0.,
        1.,
    );
    rows.boolean(
        0xA101,
        "调度器",
        "模块耗时测量",
        &config["profiling_enabled"],
    );
    rows.boolean(
        0xA102,
        "调度器",
        "运行事件记录",
        &config["event_log_enabled"],
    );
    let measured = config["torque_calibration"]["count"].as_u64().unwrap_or(0) > 0;
    let effort = if measured { "N·m" } else { "A" };
    let modes = config["supported_modes"].as_u64().unwrap_or(0);
    if modes & ((1 << 3) | (1 << 7)) != 0 {
        rows.0.push(json!({
            "sdoId": 0x4502,
            "group": "位置环",
            "label": "全闭环",
            "value": u8::from(config["position"]["full_closed_loop"] == true),
            "type": "bool",
            "options": {"0": "关闭", "1": "开启"},
            "requiresDisabled": true,
            "writable": false,
            "preview": true
        }));
        rows.add(
            0x4503,
            "位置环",
            "Kp",
            "1/s",
            number(&config["position"]["kp"]),
            0.,
            1000.,
        );
    }
    if config["pd_enabled"] == true {
        let base = if measured { 0x4304 } else { 0x4302 };
        rows.add(
            base,
            "PD 环",
            "Kp",
            &format!("{effort}/rad"),
            number(&config["pd_kp"]),
            0.,
            1000.,
        );
        rows.add(
            base + 1,
            "PD 环",
            "Kd",
            &format!("{effort}/(rad/s)"),
            number(&config["pd_kd"]),
            0.,
            1000.,
        );
    }
    if values["velocityEnabled"] == true {
        rows.0.push(json!({
            "sdoId":0x4101, "group":"速度源", "label":"速度计算方式", "unit":"",
            "value":number(&config["velocity_observer"]["method"]), "min":0., "max":1., "integer":true,
            "options":{"0":"锁相环 (PLL)","1":"差分 + 低通"},
            "requiresDisabled":true, "writable":false, "preview":true
        }));
        let (id, name) = if values["capabilities"]["velocity"]["method"] == "difference" {
            (0x4103, "滤波截止频率")
        } else {
            (0x4102, "锁相环带宽")
        };
        rows.add(
            id,
            "速度环",
            name,
            "Hz",
            number(&config["velocity_observer"]["bandwidth_hz"]),
            0.001,
            500000. / control_us,
        );
        let base = if measured { 0x4404 } else { 0x4402 };
        rows.add(
            base,
            "速度环",
            "Kp",
            &format!("{effort}/(rad/s)"),
            number(&config["velocity"]["kp"]),
            0.,
            1000.,
        );
        rows.add(
            base + 1,
            "速度环",
            "Ki",
            &format!("{effort}/rad"),
            number(&config["velocity"]["ki"]),
            0.,
            1000.,
        );
    }
    if config["overvelocity_enabled"] == true {
        rows.add(
            0xD401,
            "安全保护",
            "超速阈值",
            "rad/s",
            number(&config["overvelocity_limit_rad_s"]),
            0.1,
            10000.,
        );
        rows.add(
            0xD402,
            "安全保护",
            "超速触发时间",
            "ms",
            number(&config["overvelocity_duration_us"]) / 1000.,
            1.,
            10000.,
        );
    }
    if config["oscillation_enabled"] == true {
        rows.add(
            0xD403,
            "安全保护",
            "振荡电流阈值",
            "A",
            number(&config["oscillation_amplitude_a"]),
            0.1,
            capacity.max(0.1),
        );
        rows.add(
            0xD404,
            "安全保护",
            "振荡触发周数",
            "",
            number(&config["oscillation_cycles"]),
            2.,
            32.,
        );
        rows.add(
            0xD405,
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
        (0x8101, "motor_temperature_cutoff_hz", "电机"),
        (0x8102, "inverter_temperature_cutoff_hz", "驱动板"),
    ] {
        let hz = number(&config[key]);
        if hz > 0. {
            rows.add(
                id,
                "温度低通滤波器",
                name,
                "Hz",
                hz,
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
    let velocity = number(&c["open_loop"]["velocity_limit_rad_s"]);
    if c["calibration_enabled"] == true {
        let scale = 3. * PI / (number(&c["pole_pairs"]) * number(&c["ratio"]));
        rows.add(
            0x9201,
            "电角度零位校准",
            "强拖 d 轴电流",
            "A",
            number(&c["calibration_current_a"]),
            0.001,
            current,
        );
        rows.add(
            0x9202,
            "电角度零位校准",
            "校准速度",
            "rad/s",
            scale / number(&c["calibration"]["sweep_s"]),
            scale / 30.,
            (scale / 0.01).min(velocity),
        );
    }
    if c["encoder_calibration_enabled"] == true {
        let has_sensorless_cal = (c["flux_observer_enabled"] == true
            || c["sliding_mode_observer_enabled"] == true)
            && c["velocity"].is_object()
            && number(&c["velocity"]["kp"]) > 0.0
            && number(&c["velocity"]["ki"]) > 0.0;
        rows.0.push(json!({
            "sdoId":0x9101, "group":"编码器校准", "label":"校准方式", "unit":"",
            "value":if c["encoder_calibration_observer"] == 0 { 0 } else { 1 },
            "min":0., "max":if has_sensorless_cal { 1. } else { 0. }, "integer":true,
            "options":{"0":"强拖","1":"无感"},
            "requiresDisabled":true, "writable":false, "preview":true
        }));
        rows.fields(
            c,
            "编码器校准",
            &[
                (
                    0x9102,
                    "encoder_calibration_current_a",
                    "强拖 d 轴电流",
                    "A",
                    0.001,
                    current,
                ),
                (
                    0x9103,
                    "encoder_calibration_velocity_rad_s",
                    "校准速度",
                    "rad/s",
                    0.001,
                    velocity,
                ),
            ],
        );
    }
    if c["friction_identification_enabled"] == true && c["friction_configured"] == true {
        let f = &c["friction_identification"];
        rows.0.push(json!({
            "sdoId":0x9301, "group":"摩擦与齿槽辨识", "label":"辨识模型", "unit":"",
            "value":number(&f["model"]), "min":0., "max":2., "integer":true,
            "options":{"0":"库仑 + 黏滞","1":"Stribeck","2":"LuGre"},
            "requiresDisabled":true, "writable":false, "preview":true
        }));
        rows.fields(
            f,
            "摩擦与齿槽辨识",
            &[(
                0x9302,
                "velocity_rad_s",
                "速度限幅",
                "rad/s",
                0.02,
                velocity,
            )],
        );
        rows.fields(
            c,
            "摩擦与齿槽辨识",
            &[
                (
                    0x9303,
                    "friction_heat_rate",
                    "目标温升率",
                    "°C/s",
                    0.04,
                    0.45,
                ),
                (
                    0x9304,
                    "friction_heat_limit_a",
                    "d 轴电流限幅",
                    "A",
                    0.,
                    current.min(22.),
                ),
            ],
        );
    }
    if c["harmonic_reducer_torque_ripple_identification_enabled"] == true {
        rows.fields(
            &c["harmonic_reducer_torque_ripple_identification"],
            "谐波减速机力矩倍频辨识",
            &[
                (
                    0x9401,
                    "velocity_rad_s",
                    "辨识速度",
                    "rad/s",
                    0.01,
                    velocity,
                ),
                (0x9402, "current_a", "q 轴电流限幅", "A", 0.01, current),
            ],
        );
    }
    if c["torque"]["zero_enabled"] == true {
        let z = &c["torque"]["zero"];
        let tol = number(&z["position_tolerance_rad"]);
        let min_travel = if tol.is_finite() {
            (4.0 * tol + 0.0001).max(0.025)
        } else {
            0.025
        };
        rows.fields(
            z,
            "力矩传感器零位校准",
            &[
                (
                    0x9501,
                    "velocity_rad_s",
                    "校准速度",
                    "rad/s",
                    0.001,
                    velocity,
                ),
                (0x9502, "travel_rad", "往返行程", "rad", min_travel, TAU),
                (0x9503, "current_a", "q 轴电流限幅", "A", 0.01, current),
            ],
        );
    }
    if c["friction_identification_enabled"] == true && c["cogging_configured"] == true {
        rows.fields(
            &c["cogging_identification"],
            "摩擦与齿槽辨识",
            &[(0x9305, "current_a", "q 轴电流限幅", "A", 0.01, current)],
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
                0x6105,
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
                    0x6103,
                    "gain_v",
                    "滑模注入幅值",
                    "V",
                    number(&obs["signal_floor_v"]),
                    10000.,
                ),
                (
                    0x6104,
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
                (0x6102, "startup", "零速启动", "", 0., 1.),
                (0x6101, "source", "观测器", "", lo, hi),
                (0x6106, "current_a", "强拖 d 轴电流", "A", 0.001, capacity),
            ],
        );
        rows.add(
            0x6107,
            "无感",
            "切换电频率",
            "Hz",
            number(&sensor["switch_rad_s"]) / TAU,
            2.,
            1000.,
        );
        rows.add(
            0x6108,
            "无感",
            "启动加速度",
            "Hz/s",
            number(&sensor["acceleration_rad_s2"]) / TAU,
            0.01,
            1000.,
        );
        rows.add(
            0x6109,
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
                    0x610A,
                    "frequency_hz",
                    "注入频率",
                    "Hz",
                    500.,
                    500000. / current_dt,
                ),
                (0x610B, "voltage_v", "注入电压", "V", 0.01, 6.),
                (
                    0x610C,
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
        rows.boolean(0x4202, "力矩环", "力矩闭环", &controller["enabled"]);
        rows.fields(
            controller,
            "力矩环",
            &[
                (0x4203, "kt", "Kt", "", 0., 1000.),
                (0x4204, "ks", "Ks", "s", 0., 100.),
                (0x4205, "kv", "Kv", "N·m/(rad/s)", 0., 1000.),
                (0x4207, "reference_cutoff_hz", "指令低通", "Hz", 0., 200.),
                (0x4206, "slew_nm_s", "指令变化率", "N·m/s", 0., 1000.),
                (0x4208, "measurement_cutoff_hz", "测量低通", "Hz", 0., 450.),
                (0x4209, "rate_cutoff_hz", "微分低通", "Hz", 0., 450.),
            ],
        );
        rows.fields(
            t,
            "力矩环",
            &[
                (
                    0x420A,
                    "velocity_cutoff_hz",
                    "电机轴速度低通",
                    "Hz",
                    1.,
                    200.,
                ),
                (
                    0x420B,
                    "output_velocity_cutoff_hz",
                    "输出轴速度低通",
                    "Hz",
                    0.,
                    200.,
                ),
            ],
        );
    }
    let sensor_period = number(&t["sensor_period_us"]);
    if controller["configured"] == true && number(&t["dob"]["inertia_output_kg_m2"]) > 0. {
        let dt = sensor_period
            .max(control_us * number(&c["loop_dividers"]["torque"]))
            .max(1.);
        rows.fields(
            &t["dob"],
            "力矩环",
            &[
                (0x420C, "gain", "DOB 增益", "", 0., 1.),
                (
                    0x420D,
                    "cutoff_hz",
                    "DOB 截止频率",
                    "Hz",
                    0.001,
                    99000. / dt,
                ),
                (0x420E, "slew_nm_s", "DOB 变化率限幅", "N·m/s", 0., 1000.),
                (0x420F, "limit_nm", "DOB 力矩限幅", "N·m", 1e-6, 1e6),
            ],
        );
    }
    if controller["configured"] == true
        || c["torque_calibration"]["count"].as_u64().unwrap_or(0) > 0
    {
        rows.fields(
            controller,
            "力矩环",
            &[(0x4210, "limit_nm", "力矩限幅", "N·m", 0., 1e6)],
        );
    }
    let sensor = t["sensor_enabled"] == true;
    if sensor {
        rows.fields(
            t,
            "力矩传感器",
            &[(0x1403, "sensor_gain", "增益系数", "", -1000., 1000.)],
        );
        if number(&t["zero"]["output_step_rad"]) > 0. {
            rows.0.push(json!({
                "sdoId":0x1404, "group":"力矩传感器", "label":"上报补偿",
                "value":t["residual"]["mode"], "min":0, "max":2, "integer":true,
                "options":{"0":"关闭","1":"残余力矩记忆","2":"动态滞回"},
                "writable":false, "preview":true
            }));
            rows.fields(
                &t["residual"],
                "力矩传感器",
                &[(0x1405, "noise_nm", "上报零点噪声带", "N·m", 0., 0.1)],
            );
        }
        if t["thermal_gradient"]["configured"] == true {
            rows.fields(
                &t["thermal_gradient"],
                "力矩传感器热梯度补偿",
                &[
                    (0x7301, "gain", "增益", "", 0., 5.),
                    (
                        0x7302,
                        "temp_gain_nm_per_c",
                        "电机温差系数",
                        "N·m/°C",
                        -1.,
                        1.,
                    ),
                    (0x7303, "conduction_tau_s", "热传导时间常数", "s", 5., 1800.),
                    (
                        0x7304,
                        "friction_gain",
                        "减速器发热系数",
                        "N·m·s²/rad²",
                        -1.,
                        1.,
                    ),
                    (
                        0x7305,
                        "friction_tau_s",
                        "减速器散热时间常数",
                        "s",
                        10.,
                        3600.,
                    ),
                    (0x7306, "limit_nm", "力矩限幅", "N·m", 0., 10.),
                ],
            );
        }
    }
    if c["friction_configured"] == true {
        rows.fields(
            &t["friction"],
            "摩擦与齿槽补偿",
            &[
                (0x7101, "gain", "摩擦增益", "", 0., 2.),
                (0x7102, "limit_a", "摩擦 q 轴电流限幅", "A", 1e-6, 1e6),
            ],
        );
    }
    if c["cogging_configured"] == true {
        rows.fields(
            &t["cogging"],
            "摩擦与齿槽补偿",
            &[
                (0x7103, "gain", "齿槽增益", "", 0., 2.),
                (0x7104, "limit_a", "齿槽 q 轴电流限幅", "A", 1e-6, 1e6),
            ],
        );
    }
    if c["harmonic_reducer_torque_harmonic_configured"] == true {
        rows.fields(
            &t["harmonic_reducer_torque_harmonic"],
            "谐波减速机力矩倍频补偿",
            &[
                (0x7201, "gain", "增益", "", 0., 2.),
                (0x7202, "limit_nm", "力矩限幅", "N·m", 1e-6, 1e6),
            ],
        );
    }
    let filter = &t["filter"];
    if number(&filter["cutoff_hz"]) > 0. {
        rows.fields(
            filter,
            "负载力矩低通滤波器",
            &[(
                0x8201,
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
            "谐波减速机力矩倍频动态陷波器",
            &[(0x8309, "tracking_q", "Q", "", 0.1, 1000.)],
        );
        for (idx, order) in filter["motor_orders"]
            .as_array()
            .into_iter()
            .flatten()
            .take(8)
            .enumerate()
        {
            rows.add(
                0x8301 + idx as u32,
                "谐波减速机力矩倍频动态陷波器",
                &format!("倍频 {}", idx + 1),
                "",
                number(order),
                0.,
                1000.,
            );
        }
    }
}
