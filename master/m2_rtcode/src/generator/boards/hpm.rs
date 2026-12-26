use crate::generator::{array, issue, text};
use serde_json::{Value, json};
pub const ADAPTER: &str = "hpm5e3y-ytd";
pub(crate) const APP_ENTRY_OFFSET: u64 = 0x3000;
pub(crate) const MANAGED_APP_ENTRY_OFFSET: u64 = 0x100;
pub fn is_target(p: &Value) -> bool {
    crate::platforms::for_project(p).is_some_and(|p| p.backend == crate::platforms::Backend::Hpm5e)
}
pub fn memory_policy(_p: &Value) -> Value {
    json!({"version":"hpm5e3y-default-cache-v1","mode":"platform-default","rv32":{"instructionCache":true,"dataCache":true},"regions":[{"address":0xF0200000u32,"size":32768,"cacheable":false,"bufferable":false,"shareable":true},{"address":0x01200000u32,"size":262144,"cacheable":true,"writePolicy":"write-back","shareable":false}],"adcTransport":"dual-adc-preemption-dma-ahb-sram","privateState":"axi-sram","debugMailbox":"ahb-sram","hardwareVerified":true})
}
pub fn inspect(p: &Value) -> Value {
    let cat = crate::configuration::catalog();
    let preset = &array(&cat["boardPresets"])
        .iter()
        .find(|p| p["id"] == "ytd-hpm5e3y")
        .expect("bundled HPM board")["driver"];
    let param = |id: &str| &p["instances"][id]["parameters"];
    let hw = &preset["hardware"];
    let board = param("hw-peripherals");
    let sensors = param("hw-drivers");
    let driver = crate::model::active_equipment(p, "drivers");
    let mut issues = Vec::new();
    for (path, reason) in crate::generator::foc_policy::unsupported(p) {
        issues.push(issue("board-binding", &reason, &path));
    }
    let mut require = |ok: bool, path: &str, message: &str| {
        if !ok {
            issues.push(issue("board-binding", message, path));
        }
    };
    require(
        p["target"]["board"] == preset["board"],
        "target.board",
        "请选择 YTD-DRV-HPMMAIN62H-V101 板型",
    );
    require(
        matches!(
            p["operation"]["transport"].as_str(),
            Some("jlink" | "canfd" | "ethercat")
        ),
        "operation.transport",
        "HPM 板当前支持 J-Link, CAN-FD (MCAN0 PB00/PB01/PB02) 与片上 EtherCAT ESC",
    );
    for key in ["clockSource", "oscillatorHz", "busClockHz", "timerClockHz"] {
        require(
            param("hw-platform")[key] == hw["hw-platform"][key],
            &format!("hw-platform.{key}"),
            "本板使用 24 MHz 晶振, 200 MHz 总线和 PWM 时钟",
        );
    }
    let core = &param("hw-platform")["coreConfigs"]["rv32"];
    for key in [
        "clockHz",
        "systemTickHz",
        "floatAbi",
        "irqPriorityBits",
        "controlIrqPriority",
        "communicationIrqPriority",
    ] {
        require(
            core[key] == hw["hw-platform"]["coreConfigs"]["rv32"][key],
            &format!("hw-platform.coreConfigs.rv32.{key}"),
            "HPM 板使用 480 MHz, 硬浮点及预设 PLIC 优先级",
        );
    }
    require(
        p["execution"]["bootCore"] == "rv32"
            && p["execution"]["assignments"]
                .as_object()
                .is_some_and(|a| a.values().all(|v| v == "rv32")),
        "execution",
        "本板所有模块必须分配至 RV32 单核",
    );
    for key in [
        "gateDriverCapability",
        "gateDriverModel",
        "gateDriverEnablePin",
        "gateDriverEnableLevel",
    ] {
        require(
            sensors[key] == hw["hw-drivers"][key],
            &format!("hw-drivers.{key}"),
            "栅极使能必须为 PF06 低电平有效, 栅极驱动器不使用 SPI 寄存器配置",
        );
    }

    require(
        sensors["torqueCapability"] != "present",
        "hw-drivers",
        "当前 HPM 适配暂不支持力矩传感器",
    );
    let encoder_wired = ["encoderCapability", "outputEncoderCapability"]
        .iter()
        .any(|key| sensors[key] == "present");
    if !encoder_wired {
        require(
            p["instances"]["algo-calibration"]["enabled"] == false
                && p["instances"]["algo-calibration"]["runtimeEnabled"] == false,
            "algo-calibration",
            "未配置编码器时, 暂不提供电角度校准与校准备份",
        );
        require(
            matches!(
                param("algo-current")["angleSource"].as_str(),
                Some("flux" | "smo")
            ),
            "algo-current.angleSource",
            "未配置编码器时, 请选择无感电角度源",
        );
    } else {
        let output_present = sensors["outputEncoderCapability"] == "present";
        require(
            sensors["motorEncoderVendor"] == "gongwang"
                && (!output_present || sensors["outputEncoderVendor"] == "gongwang"),
            "hw-drivers.motorEncoderVendor",
            "HPM 板当前已适配弓望(GW)编码器",
        );
        require(
            matches!(
                param("algo-current")["angleSource"].as_str(),
                Some("encoder" | "flux" | "smo")
            ),
            "algo-current.angleSource",
            "请选择有感或无感电角度源",
        );
    }
    for key in ["adcClockHz", "adcBits", "adcReferenceV"] {
        require(
            board[key] == hw["hw-peripherals"][key],
            &format!("hw-peripherals.{key}"),
            "本板 ADC 使用 50 MHz, 16 位及 3.3 V 外部参考",
        );
    }
    let bus_scale = driver["busVoltageScale"].as_f64().unwrap_or(0.0);
    require(
        bus_scale.is_finite() && bus_scale > 0.0 && (bus_scale as f32 * 3.3f32).is_finite(),
        "driver.busVoltageScale",
        "母线电压转换系数必须为正数",
    );
    for key in [
        "shuntResistanceOhm",
        "currentAmplifierGain",
        "phaseCurrentScale",
    ] {
        let value = driver[key].as_f64().unwrap_or(0.0);
        require(
            value.is_finite() && value > 0.0,
            &format!("driver.{key}"),
            "相电流采样参数必须为正数",
        );
    }
    let hz = board["pwmHz"].as_u64().unwrap_or(0);
    let dead = board["deadtimeNs"].as_u64().unwrap_or(0);
    require(
        (10000..=40000).contains(&hz) && 200_000_000u64.is_multiple_of(hz.max(1)),
        "hw-peripherals.pwmHz",
        "PWM 频率须在 10–40 kHz 且整除 200 MHz",
    );
    require(
        (100..=2000).contains(&dead) && (dead * 400).is_multiple_of(1000),
        "hw-peripherals.deadtimeNs",
        "死区须为 100–2000 ns, 且能精确换算成 PWM 半时钟周期",
    );
    let resources = array(&board["resources"]);
    let fixed = array(&hw["hw-peripherals"]["resources"]);
    let mut cycles = [20.0; 6];
    let mut models = [0u32; 2];
    let mut adc_channels = [0u32; 6];
    let mut adc_ports = [0u32; 6];
    let mut adc_pins = [0u32; 6];
    let mut pwm_ports = [0u32; 6];
    let mut pwm_pins = [0u32; 6];
    for (i, expected) in fixed.iter().take(7).enumerate() {
        let rows: Vec<_> = resources
            .iter()
            .filter(|r| r["id"] == expected["id"])
            .collect();
        require(
            rows.len() == 1,
            "hw-peripherals.resources",
            "请保留板型预设的三相电流, 母线, 温度及 PWM 通道",
        );
        let Some(r) = rows.first() else { continue };
        require(
            ["kind", "preset", "instance", "pins"]
                .iter()
                .all(|k| r[*k] == expected[*k]),
            "hw-peripherals.resources",
            "外设接线与 YTD 板原理图不一致",
        );
        if i < 6 {
            if let Some((sig, pad)) = r["pins"]
                .as_object()
                .and_then(|map| map.iter().next())
                .and_then(|(s, v)| Some((s.strip_prefix("IN")?.parse::<u32>().ok()?, v.as_str()?)))
                && let Some((port, pin)) = crate::neo_pins::hpm_number(pad)
            {
                adc_channels[i] = sig;
                adc_ports[i] = u32::from(port);
                adc_pins[i] = u32::from(pin);
            }
            cycles[i] = r["settings"]["sampleCycles"].as_f64().unwrap_or(0.0);
            require(
                [20.0, 40.0, 80.0].contains(&cycles[i])
                    && r["settings"]["adcBits"] == 16
                    && r["settings"]["trigger"] == "PWM0",
                "hw-peripherals.resources",
                "ADC 需配置 16 位, PWM0 触发和 20/40/80 周期采样",
            );
            if i < 3 {
                let gain = r["settings"]["currentGain"].as_f64().unwrap_or(0.0);
                require(
                    gain.is_finite() && gain > 0.0,
                    "hw-peripherals.resources",
                    "相电流模拟链路增益必须为正数",
                );
            }
            if i >= 4 {
                require(
                    r["settings"]["dividerOhm"] == expected["settings"]["dividerOhm"],
                    "hw-peripherals.resources",
                    "板载 NTC 下拉为 3.3kΩ, 电机 NTC 下拉为 10kΩ",
                );
                let model = if i == 4 {
                    text(&r["settings"]["ntcModel"])
                } else {
                    text(&crate::model::active_equipment(p, "actuators")["motor"]["ntcModel"])
                };
                models[i - 4] = match model {
                    "PT5_25E2" => 1,
                    "NCP15XV103J03RC" => 2,
                    "CA_NTC24C018" => 3,
                    "B3900_100K" => 4,
                    _ => 0,
                };
                if i == 4 {
                    require(
                        models[0] != 0,
                        "hw-peripherals.resources",
                        "请在驱动板选型中选择有效的板载 NTC 型号",
                    );
                }
            }
        } else {
            for (slot, sig) in ["P0", "P1", "P2", "P3", "P4", "P5"].into_iter().enumerate() {
                if let Some((port, pin)) = r["pins"][sig]
                    .as_str()
                    .and_then(crate::neo_pins::hpm_number)
                {
                    pwm_ports[slot] = u32::from(port);
                    pwm_pins[slot] = u32::from(pin);
                }
            }
            require(
                r["settings"]["alignment"] == "center" && r["settings"]["polarity"] == "high",
                "hw-peripherals.resources",
                "本板 PWM 需中心对齐, 高有效互补输出",
            );
        }
    }
    let is_hpm_uart = |r: &Value| {
        r["kind"] == "uart" && matches!(r["instance"].as_str(), Some("UART0" | "UART4"))
    };
    let uart: Vec<_> = resources.iter().filter(|r| is_hpm_uart(r)).collect();
    for r in resources {
        let is_fixed = fixed.iter().any(|f| f["id"] == r["id"]);
        let is_encoder_uart = encoder_wired && is_hpm_uart(r);
        require(
            is_fixed || is_encoder_uart,
            "hw-peripherals.resources",
            "当前 HPM 固件尚未实现该新增外设, 不能忽略后编译",
        );
    }
    let mut encoder_json = json!({});
    let mut encoder_baud = 0u64;
    if encoder_wired {
        let baud = uart
            .first()
            .and_then(|r| r["settings"]["bitrate"].as_u64())
            .unwrap_or(0);
        encoder_baud = baud;
        let uart_pins_ok = uart.first().is_some_and(|u| match u["instance"].as_str() {
            Some("UART0") => u["pins"] == json!({"TX":"PC00","RX":"PC01","DE":"PC02"}),
            Some("UART4") => u["pins"] == json!({"TX":"PC16","RX":"PC17","DE":"PC18"}),
            _ => false,
        });
        require(
            uart.len() == 1
                && uart_pins_ok
                && uart[0]["settings"]["physical"] == "rs485"
                && uart[0]["settings"]["parity"] == "none"
                && uart[0]["settings"]["stopBits"] == "1"
                && baud > 0
                && baud <= 6250000
                && 100_000_000u64.is_multiple_of(baud.max(1))
                && sensors["motorEncoderBitrate"].as_u64() == Some(baud),
            "hw-peripherals.resources.UART0",
            "编码器接口须为 UART0 (PC00/PC01/PC02) 或 UART4 (PC16/PC17/PC18), RS-485 8N1, 波特率须与驱动参数一致且整除 100 MHz",
        );
        let output_present = sensors["outputEncoderCapability"] == "present";
        let uart_id = uart.first().map(|r| text(&r["id"])).unwrap_or("");
        for prefix in ["motorEncoder", "outputEncoder"] {
            if prefix == "outputEncoder" && !output_present {
                continue;
            }
            require(
                sensors[format!("{prefix}Interface")] == "uart"
                    && sensors[format!("{prefix}Resource")] == uart_id
                    && sensors[format!("{prefix}AngleDomain")] == "mechanical",
                "hw-drivers",
                "编码器须绑定至同一 RS-485 串口资源, 且角度域为机械角",
            );
        }
        let m_cmds = array(&sensors["motorEncoderCommands"]);
        let o_cmds = array(&sensors["outputEncoderCommands"]);
        let one_byte = |value: &Value| {
            let parts: Vec<_> = text(value).split_whitespace().collect();
            if parts.len() == 1 && parts[0].len() == 2 {
                u8::from_str_radix(parts[0], 16).ok()
            } else {
                None
            }
        };
        if !output_present {
            require(
                m_cmds.len() == 1,
                "hw-drivers.motorEncoderCommands",
                "请为电机轴配置 1 条弓望请求命令",
            );
            if let Some(motor) = m_cmds.first() {
                let frame_bytes = motor["frameBytes"].as_u64().unwrap_or(0);
                let req = one_byte(&motor["requestHex"]);
                let hdr = one_byte(&motor["headerHex"]);
                let valid_layout = (frame_bytes == 8
                    && req == Some(0x1b)
                    && hdr == Some(0x1b)
                    && motor["dataOffset"] == 1
                    && motor["statusOffset"] == 6)
                    || (frame_bytes == 11
                        && motor["dataOffset"] == 2
                        && motor["statusOffset"] == 9)
                    || (frame_bytes == 9 && motor["dataOffset"] == 1 && motor["statusOffset"] == 7);
                let m_rate = sensors["motorEncoderRateHz"].as_f64().unwrap_or(0.0);
                let m_timeout = sensors["motorEncoderTimeoutUs"].as_u64().unwrap_or(0);
                let m_counts = sensors["motorEncoderCountsPerRev"]
                    .as_u64()
                    .unwrap_or_else(|| {
                        let bits = sensors["encoderBits"].as_u64().unwrap_or(0);
                        if (1..=24).contains(&bits) {
                            1u64 << bits
                        } else {
                            0
                        }
                    });
                require(
                    valid_layout
                        && req.is_some()
                        && hdr.is_some()
                        && (1.0..=40000.0).contains(&m_rate)
                        && (1e6 / m_rate).fract() == 0.0
                        && m_timeout > 0
                        && (2..=(1u64 << 24)).contains(&m_counts),
                    "hw-drivers.motorEncoderCommands",
                    "弓望单轴编码器帧格式, 请求频率, 超时或分辨率配置无效",
                );
                encoder_json = json!({
                    "request_byte": req,
                    "header_byte": hdr,
                    "frame_bytes": frame_bytes,
                    "motor_offset": motor["dataOffset"],
                    "output_offset": 0,
                    "status_offset": motor["statusOffset"],
                    "status_mask": motor["statusMask"],
                    "status_expected": motor["statusExpected"],
                    "checksum_start": motor["checksumStart"],
                    "motor_counts_per_rev": m_counts,
                    "output_counts_per_rev": 0,
                    "motor_scale_rad": motor["valueScale"],
                    "output_scale_rad": 0.0,
                    "motor_offset_rad": motor["valueOffset"],
                    "output_offset_rad": 0.0,
                    "request_period_us": if m_rate > 0.0 { (1e6 / m_rate) as u64 } else { 0 },
                    "response_timeout_us": m_timeout,
                    "motor_fresh_timeout_us": m_timeout,
                    "output_fresh_timeout_us": m_timeout,
                    "startup_delay_us": motor["startupDelayUs"]
                });
            }
        } else {
            require(
                m_cmds.len() == 1 && o_cmds.len() == 1,
                "hw-drivers.motorEncoderCommands",
                "请为电机轴与输出轴各配置 1 条弓望请求命令",
            );
            if let (Some(motor), Some(output)) = (m_cmds.first(), o_cmds.first()) {
                let frame_bytes = motor["frameBytes"].as_u64().unwrap_or(0);
                let req = one_byte(&motor["requestHex"]);
                let hdr = one_byte(&motor["headerHex"]);
                let valid_layout = (frame_bytes == 11
                    && motor["dataOffset"] == 2
                    && output["dataOffset"] == 6
                    && motor["statusOffset"] == 9)
                    || (frame_bytes == 10
                        && req == Some(0x9a)
                        && hdr == Some(0x9a)
                        && motor["dataOffset"] == 1
                        && output["dataOffset"] == 3
                        && motor["statusOffset"] == 8)
                    || (frame_bytes == 9
                        && motor["dataOffset"] == 1
                        && output["dataOffset"] == 4
                        && motor["statusOffset"] == 7);
                let m_rate = sensors["motorEncoderRateHz"].as_f64().unwrap_or(0.0);
                let o_rate = sensors["outputEncoderRateHz"].as_f64().unwrap_or(0.0);
                let m_timeout = sensors["motorEncoderTimeoutUs"].as_u64().unwrap_or(0);
                let o_timeout = sensors["outputEncoderTimeoutUs"].as_u64().unwrap_or(0);
                let m_counts = sensors["motorEncoderCountsPerRev"]
                    .as_u64()
                    .unwrap_or_else(|| {
                        let bits = sensors["encoderBits"].as_u64().unwrap_or(0);
                        if (1..=24).contains(&bits) {
                            1u64 << bits
                        } else {
                            0
                        }
                    });
                let o_counts = sensors["outputEncoderCountsPerRev"]
                    .as_u64()
                    .unwrap_or_else(|| {
                        let bits = sensors["outputEncoderBits"].as_u64().unwrap_or(0);
                        if (1..=24).contains(&bits) {
                            1u64 << bits
                        } else {
                            0
                        }
                    });
                let max_counts = if frame_bytes == 10 {
                    1u64 << 20
                } else {
                    1u64 << 24
                };
                require(
                    valid_layout
                        && req.is_some()
                        && hdr.is_some()
                        && motor["requestHex"] == output["requestHex"]
                        && motor["headerHex"] == output["headerHex"]
                        && motor["frameBytes"] == output["frameBytes"]
                        && (1.0..=40000.0).contains(&m_rate)
                        && m_rate == o_rate
                        && (1e6 / m_rate).fract() == 0.0
                        && m_timeout > 0
                        && o_timeout > 0
                        && (2..=max_counts).contains(&m_counts)
                        && (2..=max_counts).contains(&o_counts),
                    "hw-drivers.motorEncoderCommands",
                    "弓望编码器帧格式, 请求频率, 超时或分辨率配置无效",
                );
                encoder_json = json!({
                    "request_byte": req,
                    "header_byte": hdr,
                    "frame_bytes": frame_bytes,
                    "motor_offset": motor["dataOffset"],
                    "output_offset": output["dataOffset"],
                    "status_offset": motor["statusOffset"],
                    "status_mask": motor["statusMask"],
                    "status_expected": motor["statusExpected"],
                    "checksum_start": motor["checksumStart"],
                    "motor_counts_per_rev": m_counts,
                    "output_counts_per_rev": o_counts,
                    "motor_scale_rad": motor["valueScale"],
                    "output_scale_rad": output["valueScale"],
                    "motor_offset_rad": motor["valueOffset"],
                    "output_offset_rad": output["valueOffset"],
                    "request_period_us": if m_rate > 0.0 { (1e6 / m_rate) as u64 } else { 0 },
                    "response_timeout_us": m_timeout.max(o_timeout),
                    "motor_fresh_timeout_us": m_timeout,
                    "output_fresh_timeout_us": o_timeout,
                    "startup_delay_us": motor["startupDelayUs"]
                });
            }
        }
    }
    let lo = param("algo-modulation")["dutyMin"].as_f64().unwrap_or(0.0);
    let hi = param("algo-modulation")["dutyMax"].as_f64().unwrap_or(1.0);
    let period = 1e9 / (hz.max(1) as f64);
    require(
        lo > 0.0 && lo < hi && hi <= 1.0 && period * lo > 2.0 * dead as f64,
        "algo-modulation",
        "最小占空比有效脉宽必须大于两倍死区, 最大占空比不能超过 1",
    );
    for (kind, index) in [
        ("inverter_overtemperature", 0),
        ("motor_overtemperature", 1),
    ] {
        if !array(&p["design"]["faults"])
            .iter()
            .any(|f| f["detection"]["kind"] == kind)
        {
            continue;
        }
        let range = match models[index] {
            1 => Some((-50.0, 300.0)),
            2 => Some((-40.0, 125.0)),
            3 => Some((-30.0, 230.0)),
            4 => Some((-40.0, 200.0)),
            _ => None,
        };
        if let Some((min, max)) = range {
            match crate::temperature::limits(p, kind) {
                Ok(limits) => require(
                    ["recovery_c", "warning_c", "trip_c"]
                        .iter()
                        .all(|key| limits[*key].as_f64().is_some_and(|v| v >= min && v <= max)),
                    "design.faults",
                    &format!("过温阈值须在所选 NTC 的 {min}~{max} °C 量程内"),
                ),
                Err(reason) => require(false, "design.faults", &reason),
            }
        } else {
            require(
                false,
                "hw-peripherals.resources",
                "启用过温保护前必须选择对应的 NTC 型号",
            );
        }
    }
    let flash = match flash(p) {
        Ok(f) => f,
        Err(e) => {
            issues.push(issue("board-binding", &e, "memory"));
            Value::Null
        }
    };
    json!({"id":ADAPTER,"ready":issues.is_empty(),"issues":issues,"hardwareVerified":true,"parameters":{"pwm_hz":hz,"deadtime_ns":dead,"adc_clock_hz":50000000,"adc_bits":16,"phase_sample_cycles":[cycles[0],cycles[1],cycles[2]],"bus_sample_cycles":cycles[3],"adc_reference_v":3.3,"bus_voltage_scale":if bus_scale > 0.0 { bus_scale } else { 25.0 },"adc_channels":adc_channels,"adc_ports":adc_ports,"adc_pins":adc_pins,"pwm_timer":0u32,"pwm_ports":pwm_ports,"pwm_pins":pwm_pins,"duty_min":lo,"duty_max":hi,"temperature_models":models,"temperature_sample_cycles":[cycles[4],cycles[5]],"temperature_divider_ohm":[3300.0,10000.0]},"encoder":encoder_json,"encoderBaud":encoder_baud,"torque":{"enabled":false},"flash":flash,"memoryPolicy":memory_policy(p)})
}
pub fn flash(p: &Value) -> Result<Value, String> {
    let memory = &p["memory"];
    let definition = crate::configuration::mcu_definition("HPM5E3Y");
    let def = &definition["memory"];
    if memory["layout"]["banks"] != def["layout"]["banks"] {
        return Err("HPM5E3Y 片内 Flash 为 0x80000000 起的 1 MiB, 4 KiB 擦除扇区".into());
    }
    let bank = &def["layout"]["banks"][0];
    let sectors = array(&bank["sectors"]);
    let minimum = definition["flashRules"]["firmware"]["rv32"]["minSectors"]
        .as_u64()
        .ok_or("缺少 RV32 Flash 启动区定义")? as usize;
    let base = bank["baseAddress"]
        .as_u64()
        .ok_or("缺少 HPM5E3Y Flash 基地址")?;
    let mut sector_ranges = Vec::with_capacity(sectors.len());
    let mut cursor = base;
    for sector in sectors {
        let size = sector["sizeKiB"]
            .as_u64()
            .filter(|n| *n > 0)
            .and_then(|v| v.checked_mul(1024))
            .ok_or("HPM5E3Y 扇区容量无效")?;
        let start = sector["offsetBytes"]
            .as_u64()
            .map(|off| base + off)
            .unwrap_or(cursor);
        let end = start + size;
        cursor = end;
        sector_ranges.push((text(&sector["id"]).to_owned(), start, end));
    }
    let dep = crate::deployment::inspect(p);
    let bootloader = crate::bootloader::resolve(p)?;
    if dep.boot == crate::deployment::BootMode::External && bootloader.is_some() {
        return Err("存在外部保留引导时, 不能同时启用 ABD 生成的整片 Bootloader".into());
    }
    let loader = if dep.boot == crate::deployment::BootMode::External {
        Some(
            crate::deployment::external_boot_range(p, bank)
                .ok_or("外部引导模式下镜像基址须避开引导区")?,
        )
    } else {
        None
    };
    let mut used: Vec<(u64, u64)> = loader.into_iter().collect();
    if let Some(configuration) = &bootloader {
        for area in [
            &configuration.loader,
            &configuration.journal[0],
            &configuration.journal[1],
            &configuration.package[0],
            &configuration.package[1],
        ] {
            used.push((
                u64::from(area.address),
                u64::from(area.address) + u64::from(area.bytes),
            ));
        }
    }
    let mut resolve_span =
        |placement: &Value, min_sectors: usize, label: &str| -> Result<(u64, u64), String> {
            let pids = array(&placement["sectorIds"]);
            if placement["bankId"] != bank["id"] || pids.len() < min_sectors {
                return Err(format!(
                    "{label} 至少需要连续分配 {min_sectors} 个片内 xpi0 扇区"
                ));
            }
            let mut ranges = Vec::with_capacity(pids.len());
            for pid in pids {
                let pid_str = text(pid);
                let &(_, start, end) = sector_ranges
                    .iter()
                    .find(|(sid, _, _)| sid == pid_str)
                    .ok_or_else(|| format!("{label} 包含未知扇区"))?;
                if used.iter().any(|&(a, b)| start < b && end > a) {
                    return Err("HPM Flash 分区重叠或重复".into());
                }
                used.push((start, end));
                ranges.push((start, end));
            }
            ranges.sort_unstable();
            if ranges.windows(2).any(|pair| pair[0].1 != pair[1].0) {
                return Err(format!("{label} 所选扇区必须连续"));
            }
            Ok((ranges[0].0, ranges.last().unwrap().1))
        };

    let managed_bootloader = p["build"]["bootloader"]["enabled"] == true;
    let layered = memory["placementMode"] == "layers";
    let (rv32_addr, rv32_bytes, layers_value) = if layered {
        if managed_bootloader {
            return Err("启用整片自研 Bootloader 时, 请使用单核连续固件分区模式".into());
        }
        let (hw_start, hw_end) = resolve_span(&memory["placements"]["hw"], minimum, "硬件层固件")?;
        if dep.boot == crate::deployment::BootMode::None && hw_start != base {
            return Err("直启模式下硬件层固件须从 s0 (0x80000000) 起始".into());
        }
        let (algo_start, algo_end) = resolve_span(&memory["placements"]["algo"], 1, "算法层固件")?;
        let (app_start, app_end) = resolve_span(&memory["placements"]["app"], 1, "应用层固件")?;
        if algo_start < hw_end || app_start < hw_end {
            return Err("算法层与应用层扇区须位于硬件层起始区之后".into());
        }
        let max_end = hw_end.max(algo_end).max(app_end);
        let layers = json!({
            "hw": {"address": hw_start, "maxBytes": hw_end - hw_start},
            "algo": {"address": algo_start, "maxBytes": algo_end - algo_start},
            "app": {"address": app_start, "maxBytes": app_end - app_start},
        });
        (hw_start, max_end - hw_start, Some(layers))
    } else {
        let (fw_start, fw_end) = resolve_span(&memory["firmware"]["rv32"], minimum, "RV32 固件")?;
        if !managed_bootloader && dep.boot == crate::deployment::BootMode::None && fw_start != base
        {
            return Err("RV32 固件须从 s0 起连续分配至少 16 KiB".into());
        }
        (fw_start, fw_end - fw_start, None)
    };

    let mut backup = json!({});
    for (id, placement) in memory["placements"].as_object().into_iter().flatten() {
        if layered && matches!(id.as_str(), "hw" | "algo" | "app") {
            continue;
        }
        let pids = array(&placement["sectorIds"]);
        if pids.is_empty() {
            continue;
        }
        if !matches!(
            id.as_str(),
            "parameters" | "motion-calibration" | "fault-records"
        ) {
            return Err("HPM 固件分配模式下仅支持参数, 校准与日志存储分区".into());
        }
        let (start, end) = resolve_span(placement, 1, id)?;
        if start < rv32_addr + rv32_bytes && end > rv32_addr {
            return Err("HPM 存储分区不能穿插在固件层区间内部".into());
        }
        let region_bytes = end - start;
        backup[id] = json!({"address": start, "maxBytes": region_bytes});
        let budget_key = match id.as_str() {
            "parameters" => "parametersKiB",
            "motion-calibration" => "motionCalibrationKiB",
            _ => "runtimeRecordsKiB",
        };
        if crate::generator::at(p, "app-sdo", budget_key)
            .as_u64()
            .unwrap_or(0)
            .saturating_mul(1024)
            > region_bytes
        {
            return Err(format!("{id} 存储分区容量不足"));
        }
    }
    let mut out = json!({
        "rv32": {"address": rv32_addr, "maxBytes": rv32_bytes},
        "parameters": backup["parameters"],
        "backup": backup
    });
    if let Some(layers) = layers_value {
        out["layers"] = layers;
    }
    if let Some((start, end)) = loader {
        out["preserved"] =
            json!([{"name":"external Bootloader","address":start,"maxBytes":end-start}]);
    }
    if let Some(configuration) = &bootloader {
        out["bootloader"] = json!({
            "loader": {"address": configuration.loader.address, "maxBytes": configuration.loader.bytes},
            "journalA": {"address": configuration.journal[0].address, "maxBytes": configuration.journal[0].bytes},
            "journalB": {"address": configuration.journal[1].address, "maxBytes": configuration.journal[1].bytes},
            "packageA": {"address": configuration.package[0].address, "maxBytes": configuration.package[0].bytes},
            "packageB": {"address": configuration.package[1].address, "maxBytes": configuration.package[1].bytes},
        });
    }
    Ok(out)
}
