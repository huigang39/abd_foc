use super::{array, text};
use serde_json::{Value, json};

pub const ADAPTER: &str = "stm32h745-neo";
pub fn effective_core_configs(project: &Value) -> Value {
    let mut cores = project["instances"]["bsp-platform"]["parameters"]["coreConfigs"].clone();
    rtcore::cache_policy::apply(text(&project["target"]["mcu"]), &mut cores);
    cores
}

fn memory_policy() -> Value {
    json!({"version":"stm32h745-default-cache-v3","mode":"platform-default","cm7":{"instructionCache":true,"dataCache":true},"cm4":{"instructionCache":false,"dataCache":false,"reason":"not-implemented-in-cortex-m4"},"regions":[{"address":0x30000000u32,"size":262144,"kind":"normal","shareable":true,"cacheable":false,"executable":false},{"address":0x30040000u32,"size":32768,"kind":"normal","shareable":true,"cacheable":false,"executable":false},{"address":0x38000000u32,"size":65536,"kind":"normal","shareable":true,"cacheable":false,"executable":false}],"privateState":"dtcm","adcTransport":"register-read-no-dma","uartTransport":"register-read-no-dma","hardwareVerified":false})
}
pub fn effective_memory_policy(project: &Value) -> Value {
    if super::hpm_board::is_target(project) {
        return super::hpm_board::memory_policy(project);
    }
    memory_policy()
}
fn issue(path: &str, message: impl Into<String>) -> Value {
    json!({"id":format!("board-{path}"),"level":"error","code":"board-binding","title":"新板级适配待完成","message":message.into(),"path":path,"moduleId":path.split('.').next().unwrap_or("target")})
}
pub fn inspect(project: &Value) -> Value {
    if super::hpm_board::is_target(project) {
        return super::hpm_board::inspect(project);
    }
    let mut issues = Vec::new();
    for (path, reason) in super::foc_policy::unsupported(project) {
        issues.push(issue(&path, reason));
    }
    let p = |id: &str| &project["instances"][id]["parameters"];
    let board = p("bsp-peripherals");
    let platform = p("bsp-platform");
    let sensors = p("bsp-drivers");
    let driver = crate::model::active_equipment(project, "drivers");
    let mut equal = |actual: &Value, expected: Value, path: &str| {
        if actual != &expected {
            issues.push(issue(
                path,
                format!("当前板级适配要求 {path} = {expected}；当前值为 {actual}。"),
            ));
        }
    };
    equal(
        &project["target"]["mcu"],
        json!("STM32H745IIK6"),
        "target.mcu",
    );
    equal(&project["target"]["board"], json!("NEO"), "target.board");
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
        equal(&platform[key], value, &format!("bsp-platform.{key}"));
    }
    for (core, clock) in [("cm7", 400000000), ("cm4", 200000000)] {
        for (key, value) in [
            ("clockHz", json!(clock)),
            ("systemTickHz", json!(1000)),
            ("floatAbi", json!("hard")),
        ] {
            equal(
                &platform["coreConfigs"][core][key],
                value,
                &format!("bsp-platform.coreConfigs.{core}.{key}"),
            );
        }
    }
    equal(
        &project["execution"]["bootCore"],
        json!("cm7"),
        "execution.bootCore",
    );
    for id in [
        "app-scheduler",
        "app-fault",
        "app-communication",
        "alg-current",
        "alg-modulation",
        "bsp-platform",
        "bsp-peripherals",
        "bsp-drivers",
    ] {
        equal(
            &project["execution"]["assignments"][id],
            json!("cm7"),
            &format!("execution.assignments.{id}"),
        );
    }
    for (key, value) in [
        ("gateDriverCapability", json!("present")),
        ("gateDriverEnablePin", json!("PE1")),
        ("gateDriverEnableLevel", json!("low")),
    ] {
        equal(&sensors[key], value, &format!("bsp-drivers.{key}"));
    }
    drop(equal);
    let resources = array(&board["resources"]);
    let phase: Vec<_> = resources
        .iter()
        .filter(|r| r["preset"] == "phase-current")
        .collect();
    let mut phase_cycles = Vec::new();
    let mut bits = Vec::new();
    for (instance, signal, pin) in [
        ("ADC1", "INP0", "PA0_C"),
        ("ADC2", "INP1", "PA1_C"),
        ("ADC3", "INP1", "PC3_C"),
    ] {
        let selected: Vec<_> = phase.iter().filter(|r| r["instance"] == instance).collect();
        if selected.len() != 1 {
            issues.push(issue(
                "bsp-peripherals.resources",
                format!("相电流采样必须唯一包含 {instance} {signal} {pin}。"),
            ));
            continue;
        }
        let r = selected[0];
        if r["kind"] != "adc"
            || r["pins"] != json!({signal:pin})
            || r["settings"]["trigger"] != "HRTIM1"
        {
            issues.push(issue(
                &format!("bsp-peripherals.resources.{}", text(&r["id"])),
                format!("{instance} 相电流接线必须为 {signal}/{pin}、HRTIM1同步触发。"),
            ));
        }
        phase_cycles.push(r["settings"]["sampleCycles"].clone());
        bits.push(r["settings"]["adcBits"].clone());
    }
    if phase.len() != 3 {
        issues.push(issue(
            "bsp-peripherals.resources",
            "板级适配需要三个已确认的相电流通道。",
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
        || bus[0]["pins"] != json!({"INP9":"PF4"})
        || bus[0]["settings"]["trigger"] != "HRTIM1"
    {
        issues.push(issue(
            "bsp-peripherals.resources",
            "母线电压采样必须唯一连接 ADC3 INP9/PF4，跟随HRTIM1触发。",
        ));
    }
    if let Some(r) = bus.first() {
        bits.push(r["settings"]["adcBits"].clone());
    }
    let adc_bits = bits.first().and_then(Value::as_u64).unwrap_or(0);
    if ![8, 10, 12, 14, 16].contains(&adc_bits) || bits.iter().any(|v| v.as_u64() != Some(adc_bits))
    {
        issues.push(issue(
            "bsp-peripherals.resources",
            "相电流与母线ADC必须使用相同的8/10/12/14/16位分辨率。",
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
            "bsp-peripherals.resources",
            "ADC采样周期必须使用ST支持值，三相采样周期必须相同。",
        ));
    }
    let pwm: Vec<_> = resources.iter().filter(|r| r["preset"] == "pwm").collect();
    if pwm.len() != 1
        || pwm[0]["instance"] != "HRTIM1"
        || pwm[0]["pins"]
            != json!({"A1":"PC6","A2":"PC7","B1":"PC8","B2":"PA8","C1":"PA9","C2":"PA10"})
        || pwm[0]["settings"]["alignment"] != "center"
        || pwm[0]["settings"]["polarity"] != "high"
    {
        issues.push(issue(
            "bsp-peripherals.resources",
            "PWM必须匹配已确认的HRTIM1三相互补输出与中心对齐、高有效接线。",
        ));
    }
    let hz = board["pwmHz"].as_f64().unwrap_or(0.0);
    if !(10000.0..=40000.0).contains(&hz) || (200000000.0 / hz).fract() != 0.0 {
        issues.push(issue(
            "bsp-peripherals.pwmHz",
            "板级PWM需为10–40kHz且整除200MHz定时器时钟。",
        ));
    }
    let deadtime = board["deadtimeNs"].as_f64().unwrap_or(f64::NAN);
    if !deadtime.is_finite() || deadtime <= 0.0 || deadtime > 2555.0 || deadtime % 5.0 != 0.0 {
        issues.push(issue(
            "bsp-peripherals.deadtimeNs",
            "当前HRTIM死区需为0–2555ns内的正5ns整数倍。",
        ));
    }
    let reference = board["adcReferenceV"].as_f64().unwrap_or(0.0);
    if !(1.62..=3.6).contains(&reference) {
        issues.push(issue(
            "bsp-peripherals.adcReferenceV",
            "当前ADC参考电压必须在1.62..3.6V内。",
        ));
    }
    let duty_min = p("alg-modulation")["dutyMin"].as_f64().unwrap_or(0.0) as f32;
    let duty_max = p("alg-modulation")["dutyMax"].as_f64().unwrap_or(1.0) as f32;
    let period_ns = 1e9f32 / hz as f32;
    let phase_time = phase_cycles
        .first()
        .and_then(Value::as_f64)
        .unwrap_or(f64::INFINITY) as f32;
    let bus_time = bus_cycles.as_f64().unwrap_or(f64::INFINITY) as f32;
    if deadtime as f32 + 200.0 + (phase_time + 2.0) * 40.0 >= period_ns * (1.0 - duty_max) * 0.5 {
        issues.push(issue(
            "alg-modulation.dutyMax",
            "最大占空比必须留出死区、200ns稳定等待和三相ADC采样窗口。",
        ));
    }
    if period_ns * duty_min <= 2.0 * deadtime as f32 {
        issues.push(issue(
            "alg-modulation.dutyMin",
            "最小有效脉宽必须大于两倍死区。",
        ));
    }
    if (phase_time + bus_time + adc_bits as f32 + 5.0) * 40.0 >= period_ns * 0.5 {
        issues.push(issue(
            "bsp-peripherals.resources",
            "相电流及母线双rank转换必须在半PWM周期内完成。",
        ));
    }
    let bus_scale = driver["busVoltageScale"].as_f64().unwrap_or(0.0);
    if !bus_scale.is_finite()
        || bus_scale <= 0.0
        || !(bus_scale as f32 * reference as f32).is_finite()
    {
        issues.push(issue(
            "driver.busVoltageScale",
            "请填写当前驱动器实际母线采样分压比例。",
        ));
    }
    let uart: Vec<_> = resources
        .iter()
        .filter(|r| r["instance"] == "USART2")
        .collect();
    let encoder_wired = [
        "encoderCapability",
        "motorEncoderCapability",
        "outputEncoderCapability",
    ]
    .iter()
    .any(|key| sensors[&key[..]] == "present");
    let baud = uart
        .first()
        .and_then(|r| r["settings"]["bitrate"].as_u64())
        .unwrap_or(0);
    if encoder_wired
        && (uart.len() != 1
            || uart[0]["kind"] != "uart"
            || uart[0]["pins"] != json!({"TX":"PD5","RX":"PD6","DE":"PD4"})
            || uart[0]["settings"]["physical"] != "rs485"
            || uart[0]["settings"]["parity"] != "none"
            || uart[0]["settings"]["stopBits"] != "1"
            || baud == 0
            || baud > 6250000
            || !100000000u64.is_multiple_of(baud.max(1))
            || project["instances"]["bsp-drivers"]["parameters"]["motorEncoderBitrate"].as_u64()
                != Some(baud))
    {
        issues.push(issue(
            "bsp-peripherals.resources.USART2",
            "编码器接口必须为USART2 PD4/PD5/PD6、RS485 8N1，驱动参数波特率须与外设一致且整除100MHz。",
        ));
    }
    let bits_key_for = |prefix: &str| -> String { format!("{prefix}EncoderBits") };
    let mut binding_wrong: Vec<String> = Vec::new();
    for (capability, prefix) in [
        ("motorEncoder", "motorEncoder"),
        ("outputEncoder", "outputEncoder"),
    ] {
        for (key, expected) in [
            (&format!("{capability}Capability"), json!("present")),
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
            "bsp-drivers.outputEncoderBinding",
            format!(
                "编码器接线与 NEO 板不符（{}）。删除编码器后重新添加即可自动修复。",
                binding_wrong.join("、")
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
                &format!("bsp-drivers.{prefix}EncoderRateHz"),
                format!(
                    "{side}编码器速率无效：需要 1..40000 Hz 且对应整数微秒周期，数据有效期 1..2^31-1 微秒。"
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
                &format!("bsp-drivers.{}", bits_key_for(prefix)),
                format!(
                    "{side}编码器每圈计数无效：需为 2..2^24，请在编码器设置中填写每转计数或位数。"
                ),
            ));
        }
    }
    if !encoder_wired {
    } else if missing_config {
        issues.push(issue(
            "bsp-drivers.outputEncoderCommands",
            "编码器协议参数未配置。删除编码器后重新添加即可自动修复。",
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
                frame_wrong.push(format!("{side}侧 valueScale（角度换算比例）"));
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
                "bsp-drivers.outputEncoderCommands",
                format!(
                    "编码器帧格式与弓望协议不符（{}）。删除编码器后重新添加即可自动修复。",
                    frame_wrong.join("、")
                ),
            ));
        }
        if one_byte(&motor["requestHex"]).is_none()
            || one_byte(&motor["headerHex"]).is_none()
            || rates[0] != rates[1]
        {
            issues.push(issue(
                "bsp-drivers.motorEncoderCommands",
                "共享编码器帧需要相同的请求周期，以及明确的单字节请求和帧头。",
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
                "bsp-drivers.outputEncoderCommands",
                format!(
                    "双编码器共享一帧：输出命令的 {} 需与电机命令一致。",
                    shared_wrong.join("、")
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
                "bsp-drivers.motorEncoderCommands",
                "编码器状态检查字段或启动延时不有效：状态字段需为字节值，偏移需小于 8。",
            ));
        }
        if sensors["motorEncoderDirection"] != "calibration"
            || sensors["outputEncoderDirection"] != "positive"
        {
            issues.push(issue(
                "bsp-drivers.motorEncoderDirection",
                "电机方向需由本次校准确定，输出编码器方向需为正向。",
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
    let flash = match super::flash::resolve(project) {
        Ok(layout) => layout,
        Err(message) => {
            issues.push(issue("memory", message));
            Value::Null
        }
    };
    let encoder = json!({"request_byte":one_byte(&motor["requestHex"]),"header_byte":one_byte(&motor["headerHex"]),"frame_bytes":9,"motor_offset":1,"output_offset":4,"status_offset":motor["statusOffset"],"status_mask":motor["statusMask"],"status_expected":motor["statusExpected"],"checksum_start":0,"motor_counts_per_rev":counts[0],"output_counts_per_rev":counts[1],"motor_scale_rad":motor["valueScale"],"output_scale_rad":output["valueScale"],"motor_offset_rad":motor["valueOffset"],"output_offset_rad":output["valueOffset"],"request_period_us":if rates[0]>0.0{(1e6/rates[0])as u64}else{0},"response_timeout_us":timeouts.iter().max(),"motor_fresh_timeout_us":timeouts[0],"output_fresh_timeout_us":timeouts[1],"startup_delay_us":motor["startupDelayUs"]});

    let motor_ntc_model =
        match text(&crate::model::active_equipment(project, "actuators")["motor"]["ntcModel"]) {
            "PT5_25E2" => 1u32,
            "NCP15XV103J03RC" => 2,
            "CA_NTC24C018" => 3,
            _ => 0,
        };
    let mut temperature_models = [0u32; 2];
    let mut temperature_cycles = [32.5f64; 2];
    let mut temperature_dividers = [0.0f64; 2];
    for resource in resources.iter().filter(|r| r["preset"] == "temperature") {
        if text(&resource["instance"]).is_empty() {
            continue;
        }
        let motor_channel = text(&resource["name"]) != "逆变器温度";
        let model = if motor_channel {
            motor_ntc_model
        } else {
            match text(&resource["settings"]["ntcModel"]) {
                "PT5_25E2" => 1,
                "NCP15XV103J03RC" => 2,
                "CA_NTC24C018" => 3,
                _ => 0,
            }
        };
        let channel = match (text(&resource["name"]), text(&resource["instance"])) {
            ("逆变器温度", "ADC2") if resource["pins"] == json!({"INP15":"PA3"}) => Some(0),
            ("电机温度 UV 相", "ADC1") if resource["pins"] == json!({"INP16":"PA0"}) => {
                Some(1)
            }
            _ => None,
        };
        let cycles = resource["settings"]["sampleCycles"].as_f64().unwrap_or(0.0);
        let divider = resource["settings"]["dividerOhm"]
            .as_f64()
            .unwrap_or(f64::NAN);
        if !divider.is_finite() || !(1.0..=1_000_000.0).contains(&divider) {
            issues.push(issue(
                &format!(
                    "bsp-peripherals.resources.{}.settings.dividerOhm",
                    text(&resource["id"])
                ),
                "请填写温度采样分压电阻（1～1000000 Ω）。",
            ));
        }
        if motor_channel && model != 0 && channel.is_none() {
            issues.push(issue(
                &format!("bsp-peripherals.resources.{}", text(&resource["id"])),
                "本板仅支持电机温度 UV 相通道(ADC1 INP16/PA0),使用软件触发。",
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
                issues.push(issue("actuator.motor.ntcModel","电机温度采样需先在电机参数中配置 NTC 型号;本板电机温度通道为 ADC1 INP16/PA0,使用软件触发。"));
            } else {
                issues.push(issue(&format!("bsp-peripherals.resources.{}",text(&resource["id"])),"温度采样需配置 NTC 型号、匹配电流 ADC 分辨率;本板支持逆变器 ADC2 INP15/PA3、电机 UV ADC1 INP16/PA0,使用软件触发。"));
            }
            continue;
        }
        let index = channel.unwrap();
        if temperature_models[index] != 0 {
            issues.push(issue(
                "bsp-peripherals.resources",
                "同一路温度采样不能重复配置。",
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
            "逆变器过温"
        };
        let range = match temperature_models[index] {
            1 => Some((-50.0, 300.0)),
            2 => Some((-40.0, 125.0)),
            3 => Some((-30.0, 230.0)),
            _ => None,
        };
        if let Some((min, max)) = range {
            if let Ok(limits) = rtcore::temperature::limits(project, kind)
                && ["recovery_c", "warning_c", "trip_c"]
                    .iter()
                    .any(|key| limits[*key].as_f64().is_none_or(|v| v < min || v > max))
            {
                issues.push(issue(
                    "design.faults",
                    format!("{title}阈值必须位于已配置温度传感器的 {min}～{max} °C 量程内。"),
                ));
            }
        } else {
            issues.push(issue(
                "design.faults",
                format!("{title}需要已接入的对应温度采样通道及有效 NTC 型号。"),
            ));
        }
    }
    let torque = super::foc_torque::inspect(project, &mut issues);
    let parameters = json!({"pwm_hz":hz,"deadtime_ns":deadtime,"adc_clock_hz":25000000,"adc_bits":adc_bits,"phase_sample_cycles":phase_cycles,"bus_sample_cycles":bus_cycles,"adc_reference_v":board["adcReferenceV"],"bus_voltage_scale":bus_scale,"duty_min":p("alg-modulation")["dutyMin"],"duty_max":p("alg-modulation")["dutyMax"],"temperature_models":temperature_models,"temperature_sample_cycles":temperature_cycles,"temperature_divider_ohm":temperature_dividers});
    json!({"id":ADAPTER,"ready":issues.is_empty(),"parameters":parameters,"encoder":encoder,"encoderBaud":baud,"torque":torque,"issues":issues,"memoryPolicy":effective_memory_policy(project),"effectiveCoreConfigs":effective_core_configs(project),"clocks":{"adcKernelHz":50000000,"adcHz":25000000,"usart2Hz":100000000},"flash":flash})
}

#[cfg(test)]
mod tests {
    use super::*;
    fn project() -> Value {
        crate::example_document()
    }
    #[test]
    fn confirmed_current_board_uses_explicit_electrical_and_wire_values() {
        let report = inspect(&project());
        assert_eq!(report["ready"], true, "{}", report["issues"]);
        assert_eq!(report["parameters"]["adc_clock_hz"], 25000000);
        assert_eq!(report["parameters"]["adc_reference_v"], 3.3);
        assert_eq!(report["encoder"]["motor_counts_per_rev"], 131072);
        assert_eq!(report["encoder"]["output_counts_per_rev"], 524288);
        assert_eq!(report["encoder"]["request_period_us"], 50);
        assert_eq!(report["encoderBaud"], 6250000);
    }
    #[test]
    fn temperature_models_come_from_motor_parameters_and_reject_unwired_configuration() {
        let mut p = project();
        p["catalog"]["actuators"][0]["motor"]["ntcModel"] = json!("PT5_25E2");
        let bits = inspect(&p)["parameters"]["adc_bits"].clone();
        let resources = p["instances"]["bsp-peripherals"]["parameters"]["resources"]
            .as_array_mut()
            .unwrap();
        resources.retain(|row| row["preset"] != "temperature");
        resources.push(json!({"id":"inverter-temperature","kind":"adc","preset":"temperature","name":"逆变器温度","instance":"ADC2","pins":{"INP15":"PA3"},"settings":{"ntcModel":"NCP15XV103J03RC","dividerOhm":3300,"adcBits":bits,"sampleCycles":32.5,"trigger":""}}));
        resources.push(json!({"id":"motor-temperature","kind":"adc","preset":"temperature","name":"电机温度 UV 相","instance":"ADC1","pins":{"INP16":"PA0"},"settings":{"dividerOhm":10000,"adcBits":bits,"sampleCycles":32.5,"trigger":""}}));
        let report = inspect(&p);
        assert_eq!(report["ready"], true, "{}", report["issues"]);
        assert_eq!(report["parameters"]["temperature_models"], json!([2, 1]));
        assert_eq!(
            report["parameters"]["temperature_sample_cycles"],
            json!([32.5, 32.5])
        );
        let mut bad = p.clone();
        bad["catalog"]["actuators"][0]["motor"]["ntcModel"] = json!("unknown");
        let report = inspect(&bad);
        assert_eq!(report["ready"], false);
        assert!(
            report["issues"]
                .as_array()
                .unwrap()
                .iter()
                .any(|i| i["path"] == "actuator.motor.ntcModel"),
            "{report}"
        );
        let mut bad = p.clone();
        bad["catalog"]["actuators"][0]["motor"]["ntcModel"] = Value::Null;
        assert_eq!(inspect(&bad)["ready"], false);
        for field in ["pin", "bits", "trigger"] {
            let mut bad = p.clone();
            let resource = bad["instances"]["bsp-peripherals"]["parameters"]["resources"]
                .as_array_mut()
                .unwrap()
                .last_mut()
                .unwrap();
            match field {
                "pin" => resource["pins"] = json!({"INP16":"PA1"}),
                "bits" => resource["settings"]["adcBits"] = json!(8),
                _ => resource["settings"]["trigger"] = json!("HRTIM1_ADCTRG2"),
            }
            assert_eq!(inspect(&bad)["ready"], false, "{field}");
        }
        let mut bad = p.clone();
        let resource = bad["instances"]["bsp-peripherals"]["parameters"]["resources"]
            .as_array_mut()
            .unwrap();
        let inverter = resource
            .iter_mut()
            .find(|r| r["id"] == "inverter-temperature")
            .unwrap();
        inverter["settings"]["ntcModel"] = json!("unknown");
        assert_eq!(inspect(&bad)["ready"], false);
    }
    #[test]
    fn cache_policy_enables_supported_caches_and_preserves_shared_memory_visibility() {
        for legacy in ["enabled", "disabled"] {
            let mut p = project();
            p["instances"]["bsp-platform"]["parameters"]["coreConfigs"]["cm7"]["dataCache"] =
                json!(legacy);
            let report = inspect(&p);
            assert_eq!(report["ready"], true, "{}", report["issues"]);
            assert_eq!(
                report["effectiveCoreConfigs"]["cm7"]["dataCache"],
                "enabled"
            );
            assert_eq!(
                report["effectiveCoreConfigs"]["cm4"]["dataCache"],
                "disabled"
            );
            for region in array(&report["memoryPolicy"]["regions"]) {
                let address = region["address"].as_u64().unwrap();
                let size = region["size"].as_u64().unwrap();
                assert_eq!(address % size, 0);
                assert_eq!(region["cacheable"], false);
                assert_eq!(region["shareable"], true);
                assert_eq!(region["executable"], false);
            }
            let regions = array(&report["memoryPolicy"]["regions"]);
            assert!(
                regions
                    .iter()
                    .any(|r| r["address"].as_u64().unwrap() <= 0x38000100
                        && r["address"].as_u64().unwrap() + r["size"].as_u64().unwrap()
                            >= 0x38000100 + 256)
            );
        }
        let mut p = project();
        p["instances"]["bsp-platform"]["parameters"]["coreConfigs"]["cm7"]["clockHz"] =
            json!(480000000);
        assert_eq!(inspect(&p)["ready"], false);
    }
    #[test]
    fn physical_adapter_rejects_unmatched_pins_and_unsafe_sample_windows() {
        for (path, value) in [
            (
                vec!["instances", "bsp-peripherals", "parameters", "deadtimeNs"],
                json!(0),
            ),
            (
                vec![
                    "instances",
                    "bsp-peripherals",
                    "parameters",
                    "adcReferenceV",
                ],
                json!(4),
            ),
            (
                vec!["instances", "alg-modulation", "parameters", "dutyMax"],
                json!(0.99),
            ),
            (
                vec!["instances", "alg-modulation", "parameters", "dutyMin"],
                json!(0.01),
            ),
            (
                vec![
                    "instances",
                    "bsp-drivers",
                    "parameters",
                    "gateDriverEnablePin",
                ],
                json!("PE2"),
            ),
            (vec!["operation", "transport"], json!("ethernet")),
        ] {
            let mut p = project();
            let mut node = &mut p;
            for key in &path[..path.len() - 1] {
                node = &mut node[*key];
            }
            node[path[path.len() - 1]] = value;
            assert_eq!(inspect(&p)["ready"], false, "{path:?}");
        }
    }
    #[test]
    fn missing_current_driver_scale_does_not_use_a_nominal_bus_voltage() {
        let mut p = project();
        let id = p["catalog"]["activeDriverId"].clone();
        let driver = p["catalog"]["drivers"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|driver| driver["id"] == id)
            .unwrap();
        driver["busVoltageScale"] = Value::Null;
        let report = inspect(&p);
        assert_eq!(report["ready"], false);
        assert!(
            array(&report["issues"])
                .iter()
                .any(|i| i["path"] == "driver.busVoltageScale")
        );
    }
}
