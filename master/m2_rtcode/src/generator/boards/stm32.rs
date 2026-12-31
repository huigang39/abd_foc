use crate::generator::{array, text};
use serde_json::{Value, json};

pub const ADAPTER: &str = "stm32h745-fftai";
pub(crate) const TIMER_POINTER: &str = "/instances/hw-platform/parameters/microsecondTimer";

pub(crate) fn default_microsecond_timer(project: &Value) -> &'static str {
    if crate::generator::foc_policy::shared_memory_enabled(project) {
        "TIM5"
    } else {
        "TIM2"
    }
}

pub(crate) fn microsecond_timer(project: &Value, choice: &Value) -> Result<&'static str, String> {
    let timer = match choice.as_str() {
        Some("TIM2") => "TIM2",
        Some("TIM5") => "TIM5",
        None if choice.is_null() => default_microsecond_timer(project),
        _ => return Err("微秒计时器仅支持 TIM2 或 TIM5".into()),
    };
    let resources = &project["instances"]["hw-peripherals"]["parameters"]["resources"];
    if array(resources).iter().any(|r| r["instance"] == timer) {
        return Err(format!("{timer} 已分配给其他外设, 无法用作微秒计时器"));
    }
    Ok(timer)
}

pub fn effective_core_configs(project: &Value) -> Value {
    let mut cores = project["instances"]["hw-platform"]["parameters"]["coreConfigs"].clone();
    crate::core_policy::apply(text(&project["target"]["mcu"]), &mut cores);
    cores
}

fn memory_policy() -> Value {
    json!({"version":"stm32h745-default-cache-v1","mode":"platform-default","cm7":{"instructionCache":true,"dataCache":true},"cm4":{"instructionCache":false,"dataCache":false,"reason":"not-implemented-in-cortex-m4"},"regions":[{"address":0x30000000u32,"size":262144,"kind":"normal","shareable":true,"cacheable":false,"executable":false},{"address":0x30040000u32,"size":32768,"kind":"normal","shareable":true,"cacheable":false,"executable":false},{"address":0x38000000u32,"size":65536,"kind":"normal","shareable":true,"cacheable":false,"executable":false}],"privateState":"dtcm","adcTransport":"register-read-no-dma","uartTransport":"register-read-no-dma","hardwareVerified":false})
}
pub fn effective_memory_policy(_project: &Value) -> Value {
    memory_policy()
}
fn issue(path: &str, message: impl Into<String>) -> Value {
    json!({"id":format!("board-{path}"),"level":"error","code":"board-binding","title":"新板级适配待完成","message":message.into(),"path":path,"moduleId":path.split('.').next().unwrap_or("target")})
}
const DEFAULT_STM32_DUTY_MIN: f64 = 0.04;
const DEFAULT_HPM_DUTY_MIN: f64 = 0.05;
const HRTIM_HIGH_FREQ_THRESHOLD_HZ: f64 = 40_000.0;
const HRTIM_TICK_NS: f64 = 5.0;
const HRTIM_CLOCK_HZ: f64 = 200_000_000.0;

pub(crate) fn minimum_duty(project: &Value, floor: f64) -> f64 {
    let base = if floor > 0.0 {
        floor
    } else if crate::generator::hpm_board::is_target(project) {
        DEFAULT_HPM_DUTY_MIN
    } else {
        DEFAULT_STM32_DUTY_MIN
    };
    let board = &project["instances"]["hw-peripherals"]["parameters"];
    let hz = board["pwmHz"].as_f64().unwrap_or(0.);
    if hz <= HRTIM_HIGH_FREQ_THRESHOLD_HZ || !crate::neo_pins::supported(project) {
        return base;
    }
    let deadtime = board["deadtimeNs"].as_f64().unwrap_or(0.);
    let ticks = (2. * deadtime / HRTIM_TICK_NS).ceil() + 1.;
    base.max(ticks * hz / HRTIM_CLOCK_HZ)
}

pub fn inspect(project: &Value) -> Value {
    let mut issues = Vec::new();
    for (path, reason) in crate::generator::foc_policy::unsupported(project) {
        issues.push(issue(&path, reason));
    }
    let p = |id: &str| &project["instances"][id]["parameters"];
    let board = p("hw-peripherals");
    let platform = p("hw-platform");
    let sensors = p("hw-drivers");
    let driver = crate::model::active_equipment(project, "drivers");
    let mut equal = |actual: &Value, expected: Value, path: &str| {
        if actual != &expected {
            issues.push(issue(
                path,
                format!("当前板级适配要求 {path} = {expected}; 当前值为 {actual}"),
            ));
        }
    };
    equal(
        &json!(crate::configuration::canonical_mcu(text(
            &project["target"]["mcu"]
        ))),
        json!("STM32H745"),
        "target.mcu",
    );
    equal(&project["target"]["board"], json!("FFTAI"), "target.board");
    equal(
        &json!(["jlink", "ethercat"].contains(&text(&project["operation"]["transport"]))),
        json!(true),
        "operation.transport",
    );
    for (key, value) in [
        ("clockSource", json!("external")),
        ("oscillatorHz", json!(25000000)),
        ("busClockHz", json!(200000000)),
        ("timerClockHz", json!(200000000)),
    ] {
        equal(&platform[key], value, &format!("hw-platform.{key}"));
    }
    for (core, clock) in [("cm7", 400000000), ("cm4", 200000000)] {
        for (key, value) in [
            ("clockHz", json!(clock)),
            ("systemTickHz", json!(crate::core_policy::STM32H745_TICK_HZ)),
            ("floatAbi", json!("hard")),
        ] {
            equal(
                &platform["coreConfigs"][core][key],
                value,
                &format!("hw-platform.coreConfigs.{core}.{key}"),
            );
        }
    }
    if !crate::generator::core_deployment::CoreDeployment::requested(project) {
        equal(
            &project["execution"]["bootCore"],
            json!("cm7"),
            "execution.bootCore",
        );
        for id in [
            "app-scheduler",
            "app-fault",
            "algo-current",
            "algo-modulation",
            "hw-platform",
            "hw-peripherals",
            "hw-drivers",
        ] {
            equal(
                &project["execution"]["assignments"][id],
                json!("cm7"),
                &format!("execution.assignments.{id}"),
            );
        }
    }
    for (key, value) in [
        ("gateDriverCapability", json!("present")),
        (
            "gateDriverEnableLevel",
            json!(if crate::generator::gate_driver::is_drv8353(project) {
                "high"
            } else {
                "low"
            }),
        ),
    ] {
        equal(&sensors[key], value, &format!("hw-drivers.{key}"));
    }
    drop(equal);
    if let Err(message) = microsecond_timer(project, &platform["microsecondTimer"]) {
        issues.push(issue("hw-platform.microsecondTimer", message));
    }
    if let Err(error) = crate::generator::core_deployment::CoreDeployment::for_project(project) {
        issues.push(issue("execution", error));
    }
    if crate::generator::foc_policy::ethercat_enabled(project)
        && !matches!(
            crate::generator::foc_policy::ethercat_core(project),
            "cm7" | "cm4"
        )
    {
        issues.push(issue(
            "execution.assignments.app-communication",
            "请选择 EtherCAT 通信运行内核",
        ));
    }
    let resources = array(&board["resources"]);
    if !crate::neo_pins::gate_options(project)
        .iter()
        .any(|o| o["value"] == sensors["gateDriverEnablePin"])
    {
        issues.push(issue(
            "hw-drivers.gateDriverEnablePin",
            "使能 GPIO 不可用或与外设引脚冲突",
        ));
    }
    let pwm: Vec<_> = resources.iter().filter(|r| r["preset"] == "pwm").collect();
    let pwm_instance = pwm
        .first()
        .and_then(|r| r["instance"].as_str())
        .filter(|inst| crate::neo_pins::pwm_timer_code(inst).is_some())
        .unwrap_or("HRTIM1");
    let mut adc = crate::neo_pins::AdcPins::default();
    let phase: Vec<_> = resources
        .iter()
        .filter(|r| r["preset"] == "phase-current")
        .collect();
    let mut phase_cycles = Vec::new();
    let mut bits = Vec::new();
    for (index, (instance, role)) in [("ADC1", "u"), ("ADC2", "v"), ("ADC3", "w")]
        .into_iter()
        .enumerate()
    {
        if let Some(position) = phase.iter().position(|r| r["instance"] == instance)
            && crate::configuration::phase_current_role(phase[position], position) != role
        {
            issues.push(issue(
                &format!("hw-peripherals.resources.{}", text(&phase[position]["id"])),
                format!(
                    "本板固定接线 {instance} 采样 {} 相电流",
                    role.to_uppercase()
                ),
            ));
        }
        let selected: Vec<_> = phase.iter().filter(|r| r["instance"] == instance).collect();
        if selected.len() != 1 {
            issues.push(issue(
                "hw-peripherals.resources",
                format!("相电流采样必须唯一包含 {instance}"),
            ));
            continue;
        }
        let r = selected[0];
        if r["kind"] != "adc"
            || !adc.assign(project, r, index)
            || r["settings"]["trigger"] != pwm_instance
        {
            issues.push(issue(
                &format!("hw-peripherals.resources.{}", text(&r["id"])),
                format!("{instance} 相电流需选择有效的空闲输入引脚并使用 {pwm_instance} 同步触发"),
            ));
        }
        phase_cycles.push(r["settings"]["sampleCycles"].clone());
        bits.push(r["settings"]["adcBits"].clone());
    }
    if phase.len() != 3 {
        issues.push(issue(
            "hw-peripherals.resources",
            "板级适配需要三个已确认的相电流通道",
        ));
    }
    let bus: Vec<_> = resources
        .iter()
        .filter(|r| r["preset"] == "bus-voltage")
        .collect();
    let bus_cycles = bus
        .first()
        .map(|r| r["settings"]["sampleCycles"].clone())
        .unwrap_or(Value::Null);
    if bus.len() != 1
        || bus[0]["instance"] != "ADC3"
        || !adc.assign(project, bus[0], 3)
        || bus[0]["settings"]["trigger"] != pwm_instance
    {
        issues.push(issue(
            "hw-peripherals.resources",
            format!("母线电压采样必须唯一连接 ADC3 空闲输入, 跟随{pwm_instance}触发"),
        ));
    }
    if let Some(r) = bus.first() {
        bits.push(r["settings"]["adcBits"].clone());
    }
    let adc_bits = bits.first().and_then(Value::as_u64).unwrap_or(0);
    if ![8, 10, 12, 14, 16].contains(&adc_bits) || bits.iter().any(|v| v.as_u64() != Some(adc_bits))
    {
        issues.push(issue(
            "hw-peripherals.resources",
            "相电流与母线ADC必须使用相同的8/10/12/14/16位分辨率",
        ));
    }
    const CYCLES: [f64; 8] = [1.5, 2.5, 8.5, 16.5, 32.5, 64.5, 387.5, 810.5];
    if phase_cycles
        .iter()
        .chain([&bus_cycles])
        .any(|v| v.as_f64().is_none_or(|n| !CYCLES.contains(&n)))
        || phase_cycles.windows(2).any(|v| v[0] != v[1])
    {
        issues.push(issue(
            "hw-peripherals.resources",
            "ADC采样周期必须使用ST支持值, 三相采样周期必须相同",
        ));
    }
    let mut pwm_timer = 0u32;
    let mut pwm_ports = [0u8; 6];
    let mut pwm_pins = [0u8; 6];
    let pwm_valid = pwm.len() == 1
        && pwm[0]["settings"]["alignment"] == "center"
        && pwm[0]["settings"]["polarity"] == "high"
        && crate::neo_pins::pwm_timer_code(text(&pwm[0]["instance"])).is_some_and(|code| {
            pwm_timer = code;
            let Some(sigs) = crate::neo_pins::pwm_signals(text(&pwm[0]["instance"])) else {
                return false;
            };
            let Some(map) = pwm[0]["pins"].as_object() else {
                return false;
            };
            if map.len() != 6 || !crate::neo_pins::valid(project, pwm[0]) {
                return false;
            }
            for (i, &sig) in sigs.iter().enumerate() {
                let Some((port, pin)) = map
                    .get(sig)
                    .and_then(Value::as_str)
                    .and_then(crate::neo_pins::number)
                else {
                    return false;
                };
                pwm_ports[i] = port;
                pwm_pins[i] = pin;
            }
            true
        });
    if !pwm_valid {
        issues.push(issue(
            "hw-peripherals.resources",
            "PWM必须匹配有效的 HRTIM1 / TIM1 / TIM8 三相互补引脚与中心对齐, 高有效接线",
        ));
    }
    let hz = board["pwmHz"].as_f64().unwrap_or(0.0);
    let adc_trigger_divider = crate::generator::timing::adc_trigger_divider(project);
    if !(10000.0..=100000.0).contains(&hz) || hz.fract() != 0. || (200000000.0 / hz).fract() != 0.0
    {
        issues.push(issue(
            "hw-peripherals.pwmHz",
            "PWM 需在 10–100 kHz 之间且整除 200 MHz 定时器时钟",
        ));
    }
    if hz > 40_000. && adc_trigger_divider == 1 {
        issues.push(issue(
            "hw-peripherals.currentLoopDivider",
            "高频 PWM 需分频至 10–40 kHz 的整数微秒采样周期, 例如 100 kHz 配 5 分频",
        ));
    }
    let deadtime = board["deadtimeNs"].as_f64().unwrap_or(f64::NAN);
    if !deadtime.is_finite() || deadtime <= 0.0 || deadtime > 2555.0 || deadtime % 5.0 != 0.0 {
        issues.push(issue(
            "hw-peripherals.deadtimeNs",
            "当前HRTIM死区需为0–2555ns内的正5ns整数倍",
        ));
    }
    let reference = board["adcReferenceV"].as_f64().unwrap_or(0.0);
    if !(1.62..=3.6).contains(&reference) {
        issues.push(issue(
            "hw-peripherals.adcReferenceV",
            "当前ADC参考电压必须在1.62..3.6V内",
        ));
    }
    let duty_min = minimum_duty(
        project,
        p("algo-modulation")["dutyMin"].as_f64().unwrap_or(0.0),
    ) as f32;
    let duty_max = p("algo-modulation")["dutyMax"].as_f64().unwrap_or(1.0) as f32;
    let period_ns = 1e9f32 / hz as f32;
    let phase_time = phase_cycles
        .first()
        .and_then(Value::as_f64)
        .unwrap_or(f64::INFINITY) as f32;
    let bus_time = bus_cycles.as_f64().unwrap_or(f64::INFINITY) as f32;
    if !(0.0 < duty_min && duty_min < duty_max && duty_max <= 1.0) {
        issues.push(issue(
            "algo-modulation.dutyMax",
            "最大占空比必须位于最小占空比与1之间",
        ));
    }
    if period_ns * duty_min <= 2.0 * deadtime as f32 {
        issues.push(issue(
            "algo-modulation.dutyMin",
            "最小有效脉宽必须大于两倍死区",
        ));
    }
    if (phase_time + bus_time + adc_bits as f32 + 5.0) * 40.0 >= period_ns * 0.5 {
        issues.push(issue(
            "hw-peripherals.resources",
            "相电流及母线双rank转换必须在半PWM周期内完成",
        ));
    }
    let bus_scale = driver["busVoltageScale"].as_f64().unwrap_or(0.0);
    if !bus_scale.is_finite()
        || bus_scale <= 0.0
        || !(bus_scale as f32 * reference as f32).is_finite()
    {
        issues.push(issue(
            "driver.busVoltageScale",
            "请填写当前驱动器实际母线采样分压比例",
        ));
    }
    let terminal: Vec<_> = resources
        .iter()
        .filter(|r| r["preset"] == "terminal-voltage")
        .collect();
    let mut terminal_scale = 0.0_f64;
    let mut terminal_cycles = 0.0_f64;
    let mut terminal_channels = [0u8; 3];
    let mut terminal_ports = [0u8; 3];
    let mut terminal_pins = [0u8; 3];
    if !terminal.is_empty() {
        let mut ok = terminal.len() == 3;
        let mut t_cycles = Vec::new();
        for (phase_idx, instance) in [(0usize, "ADC3"), (1usize, "ADC1"), (2usize, "ADC2")] {
            let selected: Vec<_> = terminal
                .iter()
                .filter(|r| r["instance"] == instance)
                .collect();
            if selected.len() != 1 {
                ok = false;
                continue;
            }
            let r = selected[0];
            if let Some((ch, port, pin)) = crate::neo_pins::adc_pin(project, r)
                && r["settings"]["trigger"] == pwm_instance
                && r["settings"]["adcBits"].as_u64() == Some(adc_bits)
            {
                terminal_channels[phase_idx] = ch;
                terminal_ports[phase_idx] = port;
                terminal_pins[phase_idx] = pin;
                t_cycles.push(r["settings"]["sampleCycles"].as_f64().unwrap_or(f64::NAN));
            } else {
                ok = false;
            }
        }
        let scale = driver["terminalVoltageScale"].as_f64().unwrap_or(0.0);
        if !ok
            || !scale.is_finite()
            || scale <= 0.0
            || !(scale as f32 * reference as f32).is_finite()
            || t_cycles.len() != 3
            || t_cycles.iter().any(|c| !CYCLES.contains(c))
            || t_cycles.windows(2).any(|w| w[0] != w[1])
        {
            issues.push(issue(
                "hw-peripherals.resources",
                "三相端电压采样需按 U->ADC3, V->ADC1, W->ADC2 配置有效引脚, HRTIM1 触发, 相同采样周期及转换系数",
            ));
        } else {
            terminal_scale = scale;
            terminal_cycles = t_cycles[0];
            if (phase_time + bus_time + terminal_cycles as f32 + adc_bits as f32 * 1.5 + 7.5) * 40.0
                >= period_ns * 0.5
            {
                issues.push(issue(
                    "hw-peripherals.resources",
                    "含端电压的三rank ADC转换必须在半PWM周期内完成",
                ));
            }
        }
    }
    let encoder_res_id = text(&sensors["motorEncoderResource"]);
    let torque_res_id = text(&sensors["torqueSensorResource"]);
    let uart: Vec<_> = if !encoder_res_id.is_empty() {
        resources
            .iter()
            .filter(|r| r["id"] == encoder_res_id)
            .collect()
    } else {
        resources
            .iter()
            .filter(|r| {
                matches!(r["instance"].as_str(), Some("USART2" | "USART3"))
                    && (torque_res_id.is_empty() || r["id"] != torque_res_id)
            })
            .collect()
    };
    let encoder_wired = ["encoderCapability", "outputEncoderCapability"]
        .iter()
        .any(|key| sensors[&key[..]] == "present");
    let baud = if encoder_wired {
        uart.first()
            .and_then(|r| r["settings"]["bitrate"].as_u64())
            .unwrap_or(0)
    } else {
        0
    };
    let mut encoder = json!({});
    if encoder_wired {
        if uart.len() != 1
            || !matches!(uart[0]["instance"].as_str(), Some("USART2" | "USART3"))
            || uart[0]["kind"] != "uart"
            || !["TX", "RX", "DE"]
                .iter()
                .all(|key| uart[0]["pins"][*key].is_string())
            || !crate::neo_pins::valid(project, uart[0])
            || uart[0]["settings"]["physical"] != "rs485"
            || uart[0]["settings"]["parity"] != "none"
            || uart[0]["settings"]["stopBits"] != "1"
            || baud == 0
            || baud > 6250000
            || !100000000u64.is_multiple_of(baud.max(1))
            || project["instances"]["hw-drivers"]["parameters"]["motorEncoderBitrate"].as_u64()
                != Some(baud)
        {
            issues.push(issue(
                "hw-peripherals.resources.USART2",
                "编码器接口须为 USART2 或 USART3 有效 TX/RX/DE 引脚, RS-485 8N1, 波特率须与驱动参数一致且整除 100 MHz",
            ));
        }
        let bits_key_for = |prefix: &str| -> String {
            if prefix == "motorEncoder" {
                "encoderBits".into()
            } else {
                format!("{prefix}Bits")
            }
        };
        let mut binding_wrong: Vec<String> = Vec::new();
        for (capability, prefix) in [
            ("encoder", "motorEncoder"),
            ("outputEncoder", "outputEncoder"),
        ] {
            let cap_key = format!("{capability}Capability");
            if sensors[&cap_key] != "present" {
                binding_wrong.push(cap_key);
            }
            for (key, expected) in [
                (&format!("{prefix}Interface"), json!("uart")),
                (
                    &format!("{prefix}Resource"),
                    json!(uart.first().map(|r| text(&r["id"])).unwrap_or("")),
                ),
                (&format!("{prefix}AngleDomain"), json!("mechanical")),
            ] {
                if sensors[key] != expected {
                    binding_wrong.push(key.clone());
                }
            }
        }
        if !binding_wrong.is_empty() {
            issues.push(issue(
                "hw-drivers.outputEncoderBinding",
                format!(
                    "编码器接线与 FFTAI 板不符({}). 删除编码器后重新添加即可自动修复",
                    binding_wrong.join(",")
                ),
            ));
        }
        let mut commands: Vec<Value> = Vec::new();
        let mut rates = Vec::new();
        let mut timeouts = Vec::new();
        let mut counts = Vec::new();
        let mut missing_config = false;
        for prefix in ["motorEncoder", "outputEncoder"] {
            let list = array(&sensors[format!("{prefix}Commands")]);
            if list.len() != 1 {
                missing_config = true;
                commands.push(Value::Null);
                rates.push(0.0);
                timeouts.push(0);
                counts.push(0);
                continue;
            }
            commands.push(list.first().cloned().unwrap_or(Value::Null));
            let hz = sensors[format!("{prefix}RateHz")].as_f64().unwrap_or(0.0);
            rates.push(hz);
            let timeout = sensors[format!("{prefix}TimeoutUs")].as_u64().unwrap_or(0);
            timeouts.push(timeout);
            if !(1.0..=40000.0).contains(&hz)
                || (1e6 / hz).fract() != 0.0
                || timeout == 0
                || timeout >= 0x80000000
            {
                let side = if prefix == "motorEncoder" {
                    "电机"
                } else {
                    "输出"
                };
                issues.push(issue(
                    &format!("hw-drivers.{prefix}EncoderRateHz"),
                    format!(
                        "{side}编码器速率无效: 需要 1..40000 Hz 且对应整数微秒周期, 数据有效期 1..2^31-1 微秒"
                    ),
                ));
            }
            let resolution = sensors[bits_key_for(prefix)].as_u64().unwrap_or(0);
            let count = sensors[format!("{prefix}CountsPerRev")]
                .as_u64()
                .unwrap_or_else(|| {
                    if (1..=24).contains(&resolution) {
                        1u64 << resolution
                    } else {
                        0
                    }
                });
            counts.push(count);
            if !(2..=(1 << 24)).contains(&count) {
                let side = if prefix == "motorEncoder" {
                    "电机"
                } else {
                    "输出"
                };
                issues.push(issue(
                    &format!("hw-drivers.{}", bits_key_for(prefix)),
                    format!(
                        "{side}编码器每圈计数无效: 需为 2..2^24, 请在编码器设置中填写每转计数或位数"
                    ),
                ));
            }
        }
        if missing_config {
            issues.push(issue(
                "hw-drivers.outputEncoderCommands",
                "编码器协议参数未配置. 删除编码器后重新添加即可自动修复",
            ));
        } else {
            let motor = &commands[0];
            let output = &commands[1];
            let one_byte = |value: &Value| {
                let parts: Vec<_> = text(value).split_whitespace().collect();
                if parts.len() == 1 && parts[0].len() == 2 {
                    u8::from_str_radix(parts[0], 16).ok()
                } else {
                    None
                }
            };
            let mut frame_wrong: Vec<String> = Vec::new();
            for (index, command) in commands.iter().enumerate() {
                let side = if index == 0 { "电机" } else { "输出" };
                for (key, expected) in [
                    ("purpose", json!("data")),
                    ("mode", json!("request_response")),
                    ("frameBytes", json!(9)),
                    ("dataType", json!("unsigned")),
                    ("dataBits", json!(24)),
                    ("byteOrder", json!("little")),
                    ("checksum", json!("xor8")),
                    ("checksumStart", json!(0)),
                    ("footerHex", json!("")),
                    ("dataOffset", json!(if index == 0 { 1 } else { 4 })),
                ] {
                    if command[key] != expected {
                        frame_wrong.push(format!("{side}侧 {key}"));
                    }
                }
                if command["valueScale"].as_f64().is_none_or(|scale| {
                    let narrowed = scale as f32;
                    !narrowed.is_finite() || narrowed <= 0.0
                }) {
                    frame_wrong.push(format!("{side}侧 valueScale(角度换算比例)"));
                }
                if command["valueOffset"]
                    .as_f64()
                    .is_none_or(|offset| !offset.is_finite())
                {
                    frame_wrong.push(format!("{side}侧 valueOffset"));
                }
            }
            if !frame_wrong.is_empty() {
                issues.push(issue(
                    "hw-drivers.outputEncoderCommands",
                    format!(
                        "编码器帧格式与弓望协议不符({}). 删除编码器后重新添加即可自动修复",
                        frame_wrong.join(",")
                    ),
                ));
            }
            if one_byte(&motor["requestHex"]).is_none()
                || one_byte(&motor["headerHex"]).is_none()
                || rates[0] != rates[1]
            {
                issues.push(issue(
                    "hw-drivers.motorEncoderCommands",
                    "共享编码器帧需要相同的请求周期, 以及明确的单字节请求和帧头",
                ));
            }
            let mut shared_wrong: Vec<String> = Vec::new();
            for key in [
                "requestHex",
                "headerHex",
                "frameBytes",
                "startupDelayUs",
                "statusOffset",
                "statusMask",
                "statusExpected",
                "checksumStart",
            ] {
                if motor[key] != output[key] {
                    shared_wrong.push(key.to_owned());
                }
            }
            if !shared_wrong.is_empty() {
                issues.push(issue(
                    "hw-drivers.outputEncoderCommands",
                    format!(
                        "双编码器共享一帧: 输出命令的 {} 需与电机命令一致",
                        shared_wrong.join(",")
                    ),
                ));
            }
            let mut status_wrong = false;
            for key in ["statusOffset", "statusMask", "statusExpected"] {
                if motor[key].as_u64().is_none_or(|n| n > 255) {
                    status_wrong = true;
                }
            }
            if status_wrong
                || motor["statusOffset"].as_u64().is_none_or(|n| n >= 8)
                || motor["startupDelayUs"]
                    .as_u64()
                    .is_none_or(|n| n >= 0x80000000)
            {
                issues.push(issue(
                    "hw-drivers.motorEncoderCommands",
                    "编码器状态检查字段或启动延时不有效: 状态字段需为字节值, 偏移需小于 8",
                ));
            }
        }
        let motor = &commands[0];
        let output = &commands[1];
        let one_byte = |value: &Value| {
            let parts: Vec<_> = text(value).split_whitespace().collect();
            if parts.len() == 1 && parts[0].len() == 2 {
                u8::from_str_radix(parts[0], 16).ok()
            } else {
                None
            }
        };
        encoder = json!({"request_byte":one_byte(&motor["requestHex"]),"header_byte":one_byte(&motor["headerHex"]),"frame_bytes":9,"motor_offset":1,"output_offset":4,"status_offset":motor["statusOffset"],"status_mask":motor["statusMask"],"status_expected":motor["statusExpected"],"checksum_start":0,"motor_counts_per_rev":counts[0],"output_counts_per_rev":counts[1],"motor_scale_rad":motor["valueScale"],"output_scale_rad":output["valueScale"],"motor_offset_rad":motor["valueOffset"],"output_offset_rad":output["valueOffset"],"request_period_us":if rates[0]>0.0{(1e6/rates[0])as u64}else{0},"response_timeout_us":timeouts.iter().max(),"motor_fresh_timeout_us":timeouts[0],"output_fresh_timeout_us":timeouts[1],"startup_delay_us":motor["startupDelayUs"]});
    }
    let flash = match crate::generator::flash::resolve(project) {
        Ok(layout) => layout,
        Err(message) => {
            issues.push(issue("memory", message));
            Value::Null
        }
    };

    let motor_ntc_model =
        match text(&crate::model::active_equipment(project, "actuators")["motor"]["ntcModel"]) {
            "PT5_25E2" => 1u32,
            "NCP15XV103J03RC" => 2,
            "CA_NTC24C018" => 3,
            "B3900_100K" => 4,
            _ => 0,
        };
    let mut temperature_models = [0u32; 2];
    let mut temperature_cycles = [32.5f64; 2];
    let mut temperature_dividers = [0.0f64; 2];
    for resource in resources.iter().filter(|r| r["preset"] == "temperature") {
        if text(&resource["instance"]).is_empty() {
            continue;
        }
        let motor_channel = text(&resource["name"]) != "驱动板温度";
        let model = if motor_channel {
            motor_ntc_model
        } else {
            match text(&resource["settings"]["ntcModel"]) {
                "PT5_25E2" => 1,
                "NCP15XV103J03RC" => 2,
                "CA_NTC24C018" => 3,
                "B3900_100K" => 4,
                _ => 0,
            }
        };
        let channel = match (text(&resource["name"]), text(&resource["instance"])) {
            ("驱动板温度", "ADC2") if adc.assign(project, resource, 4) => Some(0),
            ("电机温度 UV 相", "ADC1") if adc.assign(project, resource, 5) => Some(1),
            _ => None,
        };
        let cycles = resource["settings"]["sampleCycles"].as_f64().unwrap_or(0.0);
        let divider = resource["settings"]["dividerOhm"]
            .as_f64()
            .unwrap_or(f64::NAN);
        if !divider.is_finite() || !(1.0..=1_000_000.0).contains(&divider) {
            issues.push(issue(
                &format!(
                    "hw-peripherals.resources.{}.settings.dividerOhm",
                    text(&resource["id"])
                ),
                "请填写温度采样分压电阻(1~1000000 Ω)",
            ));
        }
        if motor_channel && model != 0 && channel.is_none() {
            issues.push(issue(
                &format!("hw-peripherals.resources.{}", text(&resource["id"])),
                "本板仅支持电机温度 UV 相通道(ADC1 空闲输入),使用软件触发",
            ));
            continue;
        }
        if model == 0
            || channel.is_none()
            || !CYCLES.contains(&cycles)
            || resource["settings"]["adcBits"].as_u64() != Some(adc_bits)
            || !text(&resource["settings"]["trigger"]).is_empty()
        {
            if motor_channel && model == 0 {
                issues.push(issue(
                    "actuator.motor.ntcModel",
                    "电机温度采样需先在\"电机参数\"中配置 NTC 型号; 本板电机温度通道为 ADC1 空闲输入, 使用软件触发",
                ));
            } else {
                issues.push(issue(&format!("hw-peripherals.resources.{}",text(&resource["id"])),"温度采样需配置 NTC 型号, 匹配电流 ADC 分辨率;本板支持驱动板 ADC2 空闲输入, 电机 UV ADC1 空闲输入,使用软件触发"));
            }
            continue;
        }
        let index = channel.unwrap();
        if temperature_models[index] != 0 {
            issues.push(issue(
                "hw-peripherals.resources",
                "同一路温度采样不能重复配置",
            ));
            continue;
        }
        temperature_models[index] = model;
        temperature_cycles[index] = cycles;
        temperature_dividers[index] = divider;
    }
    for (kind, index) in [
        ("motor_overtemperature", 1),
        ("inverter_overtemperature", 0),
    ] {
        if !array(&project["design"]["faults"])
            .iter()
            .any(|f| f["detection"]["kind"] == kind)
        {
            continue;
        }
        let title = if index == 1 {
            "电机过温"
        } else {
            "驱动板过温"
        };
        let range = match temperature_models[index] {
            1 => Some((-50.0, 300.0)),
            2 => Some((-40.0, 125.0)),
            3 => Some((-30.0, 230.0)),
            4 => Some((-40.0, 200.0)),
            _ => None,
        };
        if let Some((min, max)) = range {
            if let Ok(limits) = crate::temperature::limits(project, kind)
                && ["recovery_c", "warning_c", "trip_c"]
                    .iter()
                    .any(|key| limits[*key].as_f64().is_none_or(|v| v < min || v > max))
            {
                issues.push(issue(
                    "design.faults",
                    format!("\"{title}\"阈值必须位于已配置温度传感器的 {min}~{max} °C 量程内"),
                ));
            }
        } else {
            issues.push(issue(
                "design.faults",
                format!("\"{title}\"需要已接入的对应温度采样通道及有效 NTC 型号"),
            ));
        }
    }
    let torque = crate::generator::foc_torque::inspect(project, &mut issues);
    if torque["enabled"] == true
        && resources.iter().any(|r| {
            r["id"] == sensors["torqueSensorResource"] && !crate::neo_pins::valid(project, r)
        })
    {
        issues.push(issue(
            "hw-peripherals.resources.USART3",
            "力矩传感器引脚无效或与其他外设冲突",
        ));
    }
    let parameters = json!({"pwm_hz":hz,"adc_trigger_divider":adc_trigger_divider,"deadtime_ns":deadtime,"adc_clock_hz":25000000,"adc_bits":adc_bits,"adc_channels":adc.channels,"adc_ports":adc.ports,"adc_pins":adc.pins,"phase_sample_cycles":phase_cycles,"bus_sample_cycles":bus_cycles,"adc_reference_v":board["adcReferenceV"],"bus_voltage_scale":bus_scale,"duty_min":duty_min,"duty_max":p("algo-modulation")["dutyMax"],"temperature_models":temperature_models,"temperature_sample_cycles":temperature_cycles,"temperature_divider_ohm":temperature_dividers,"terminal_voltage_scale":terminal_scale,"terminal_sample_cycles":terminal_cycles,"terminal_adc_channels":terminal_channels,"terminal_adc_ports":terminal_ports,"terminal_adc_pins":terminal_pins,"pwm_timer":pwm_timer,"pwm_ports":pwm_ports,"pwm_pins":pwm_pins});
    json!({"id":ADAPTER,"ready":issues.is_empty(),"parameters":parameters,"encoder":encoder,"encoderBaud":baud,"torque":torque,"issues":issues,"memoryPolicy":effective_memory_policy(project),"effectiveCoreConfigs":effective_core_configs(project),"clocks":{"adcKernelHz":50000000,"adcHz":25000000,"usart2Hz":100000000},"flash":flash})
}
