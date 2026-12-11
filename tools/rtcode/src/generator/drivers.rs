pub mod drivers {
    use crate::generator::{array, at, catalog, contracts, modules, text};
    use serde_json::{Value, json};
    use std::collections::HashSet;
    const SERIAL: &[&str] = &["spi", "uart", "rs485", "i2c", "ssi", "biss", "can"];
    fn native_gate(p: &Value, resources: &[Value], target: &str) -> bool {
        target == "neo75h-kw-v1"
            && p["gateDriverModel"] == "discrete"
            && p["gateDriverEnablePin"] == "PE1"
            && p["gateDriverEnableLevel"] == "low"
            && resources.iter().any(|r| {
                r["id"] == "GATE_DISABLE"
                    && r["kind"] == "gpio"
                    && r["pins"]["IO"] == "PE1"
                    && r["settings"]["direction"] == "output"
                    && r["settings"]["initialLevel"] == "high"
            })
    }
    fn wire_equal(p: &Value) -> bool {
        let a = array(&p["motorEncoderCommands"]);
        let b = array(&p["outputEncoderCommands"]);
        !a.is_empty()
            && a.len() == b.len()
            && a.iter().any(|c| c["purpose"] == "data")
            && a.iter().zip(b).all(|(a, b)| {
                [
                    "purpose",
                    "mode",
                    "requestHex",
                    "headerHex",
                    "footerHex",
                    "frameBytes",
                    "checksum",
                    "checksumStart",
                    "periodUs",
                    "startupDelayUs",
                ]
                .iter()
                .all(|key| a[key] == b[key])
            })
    }
    pub(crate) fn shared(p: &Value, resources: &[Value]) -> bool {
        if p["encoderCapability"] != "present" || p["outputEncoderCapability"] != "present" {
            return false;
        }
        let motor = &p["motorEncoderResource"];
        let output = &p["outputEncoderResource"];
        let a = resources.iter().find(|r| &r["id"] == motor);
        let b = resources.iter().find(|r| &r["id"] == output);
        let same = motor == output
            || a.zip(b).is_some_and(|(a, b)| {
                a["kind"] == "uart"
                    && b["kind"] == "uart"
                    && !text(&a["instance"]).is_empty()
                    && a["instance"] == b["instance"]
            });
        let model = |value: &Value| match text(value) {
            "MC_ENCODER_GW_OUTER" | "GW 外圈" | "GW Outer" | "gongwang" | "弓望" => Some(("gw", 0)),
            "MC_ENCODER_GW_INNER" | "GW 内圈" | "GW Inner" => Some(("gw", 1)),
            "MC_ENCODER_DPT_OUTER" => Some(("dpt", 0)),
            "MC_ENCODER_DPT_INNER" => Some(("dpt", 1)),
            _ => None,
        };
        same && (model(&p["motorEncoderModel"])
            .zip(model(&p["outputEncoderModel"]))
            .is_some_and(|(a, b)| a.0 == b.0 && a.1 != b.1)
            || !text(motor).is_empty() && wire_equal(p))
    }
    fn bytes(value: &Value, max: usize) -> Result<Vec<u8>, String> {
        let text = value.as_str().ok_or("驱动帧必须是十六进制文本")?;
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        if !compact.len().is_multiple_of(2)
            || compact.len() > 2 * max
            || !compact.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err("驱动帧必须为完整且长度有效的十六进制字节".into());
        }
        compact
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16)
                    .map_err(|_| "无效字节".into())
            })
            .collect()
    }
    fn integer(value: &Value, min: i64, max: i64, label: &str) -> Result<i64, String> {
        value
            .as_i64()
            .filter(|number| (min..=max).contains(number))
            .ok_or_else(|| format!("驱动命令的{label}必须是 {min} 至 {max} 的整数"))
    }
    fn command(c: &Value) -> Result<Value, String> {
        let purpose = text(&c["purpose"]);
        let mode = text(&c["mode"]);
        let kind = text(&c["dataType"]);
        let checksum = text(&c["checksum"]);
        if !matches!(purpose, "data" | "status" | "other")
            || !matches!(mode, "request_response" | "active_upload")
            || !matches!(kind, "unsigned" | "signed" | "float32")
            || !matches!(checksum, "none" | "xor8" | "sum8" | "crc16_modbus")
            || !matches!(text(&c["byteOrder"]), "little" | "big")
        {
            return Err("驱动指令用途, 模式或帧格式未配置".into());
        }
        let request = bytes(&c["requestHex"], 32)?;
        let header = bytes(&c["headerHex"], 64)?;
        let footer = bytes(&c["footerHex"], 64)?;
        if mode == "request_response" && request.is_empty() {
            return Err("请求响应指令缺少发送字节".into());
        }
        let length = integer(&c["frameBytes"], 1, 64, "接收帧长")?;
        let offset = integer(&c["dataOffset"], 0, 63, "数据起始位置")?;
        let bits = integer(&c["dataBits"], 8, 32, "数值位宽")?;
        if ![8, 16, 24, 32].contains(&bits) || kind == "float32" && bits != 32 {
            return Err("驱动数值位宽不匹配数值格式".into());
        }
        let check_size = match checksum {
            "none" => 0,
            "crc16_modbus" => 2,
            _ => 1,
        };
        let end = length - footer.len() as i64 - check_size;
        if offset < header.len() as i64 || offset + bits / 8 > end {
            return Err("接收帧不能完整容纳帧头, 数值, 校验和帧尾".into());
        }
        let check_start = if checksum == "none" {
            0
        } else {
            integer(&c["checksumStart"], 0, 63, "校验起始位置")?
        };
        if check_size > 0 && check_start >= end {
            return Err("校验起始位置必须位于校验字段之前".into());
        }
        let status = if c["statusOffset"].is_null() {
            -1
        } else {
            integer(&c["statusOffset"], 0, 63, "状态字节位置")?
        };
        let mask = integer(&c["statusMask"], 0, 255, "状态位掩码")?;
        let expected = integer(&c["statusExpected"], 0, 255, "状态期望值")?;
        if status >= 0 && (status < header.len() as i64 || status >= end)
            || mask != 0 && status < 0
            || expected & mask != expected
        {
            return Err("驱动帧状态字节位置或位掩码无效".into());
        }
        let period = if c["periodUs"].is_null() {
            0
        } else {
            integer(&c["periodUs"], 1, 60_000_000, "执行周期")?
        };
        let delay = if c["startupDelayUs"].is_null() {
            0
        } else {
            integer(&c["startupDelayUs"], 0, 10_000_000, "启动等待")?
        };
        if purpose == "status" && (request.is_empty() || period == 0) {
            return Err("状态指令需要发送指令与正整数执行周期".into());
        }
        Ok(
            json!({"purpose":purpose,"mode":mode,"request":request,"header":header,"footer":footer,"frame_length":length,"data_offset":offset,"data_bits":bits,"value_type":kind,"big_endian":c["byteOrder"]=="big","scale":modules::finite(&c["valueScale"],"驱动数值倍率")?,"offset":modules::finite(&c["valueOffset"],"驱动数值偏移")?,"checksum":checksum,"checksum_start":check_start,"status_offset":status,"status_mask":mask,"status_expected":expected,"period_us":period,"startup_delay_us":delay}),
        )
    }
    pub fn descriptors(project: &Value) -> Result<Vec<Value>, String> {
        let p = &project["instances"]["hw-drivers"]["parameters"];
        let resources = array(at(project, "hw-peripherals", "resources"));
        let target = text(&project["build"]["firmwareTarget"]);
        let native_gate = native_gate(p, resources, target) || if crate::generator::gate_driver::is_drv8353(project) {
            crate::generator::gate_driver::source(project)?;
            true
        } else { false };
        let shared = shared(p, resources);
        if shared && !wire_equal(p) {
            return Err("同一编码器的两路反馈必须使用相同的请求与接收帧配置".into());
        }
        let mut result = Vec::new();
        for role in array(&catalog()["sensorRoles"]) {
            let prefix = text(&role["prefix"]);
            let capability = text(&role["capability"]);
            let id = text(&role["id"]);
            if p[capability] == "absent" || id == "gate" && native_gate {
                result.push(json!({"enabled":false}));
                continue;
            }
            if p[capability] != "present" {
                return Err(format!("请选择{}启用状态", text(&role["title"])));
            }
            let model = text(&p[format!("{prefix}Model")]);
            if id == "gate" && matches!(model, "discrete" | "DRV8353" | "DRV8353S") {
                return Err("此门极驱动的板级初始化尚未适配, 不能生成".into());
            }
            let transport = text(&p[format!("{prefix}Interface")]);
            if !SERIAL.contains(&transport) {
                return Err("所选传感器接口需要独立的采样驱动实现".into());
            }
            for field in array(&catalog()["sensorParams"])
                .iter()
                .filter(|field| field["sensorRole"] == role["id"])
            {
                let key = text(&field["key"]);
                let visible = field["hidden"] != true
                    && match text(&field["when"]) {
                        "drv8353" => false,
                        "hall" => p[format!("{prefix}Type")] == "hall",
                        "linear_hall" => {
                            p[format!("{prefix}Type")] == "hall"
                                && p[format!("{prefix}HallMode")] == "linear"
                        }
                        "absolute" => p[format!("{prefix}Type")] == "absolute",
                        "incremental" => p[format!("{prefix}Type")] == "incremental",
                        "periodic" => p[format!("{prefix}Timing")] == "periodic",
                        "serial" => SERIAL.contains(&transport),
                        "raw_torque" => p[format!("{prefix}Unit")] == "raw",
                        _ => true,
                    };
                if (field["required"] == true || field["sensorRequired"] == true && visible)
                    && (p[key].is_null()
                        || p[key].as_str().is_some_and(|s| {
                            s.trim().is_empty() || matches!(s, "unselected" | "unconfirmed")
                        }))
                {
                    return Err(format!(
                        "{}的{}尚未配置",
                        text(&role["title"]),
                        text(&field["label"])
                    ));
                }
            }
            let timeout = if id == "torque" {
                i64::from(abd_core::torque_sensor::FRESHNESS_US)
            } else {
                integer(
                    &p[format!("{prefix}TimeoutUs")],
                    1,
                    2_147_483_647,
                    "数据有效期",
                )?
            };
            let commands = p[format!("{prefix}Commands")]
                .as_array()
                .filter(|commands| !commands.is_empty() && commands.len() <= 4)
                .ok_or("驱动通道需要 1–4 条指令")?;
            if commands.iter().filter(|c| c["purpose"] == "data").count() != 1 {
                return Err("每个通道必须恰好有一条主数据指令".into());
            }
            let mut ids = HashSet::new();
            for c in commands {
                if text(&c["id"]).is_empty() || !ids.insert(text(&c["id"])) {
                    return Err("驱动指令 ID 无效或重复".into());
                }
            }
            result.push(json!({"enabled":true,"feedback_source":if shared&&id=="output"{1}else{0},"command_count":commands.len(),"timeout_us":timeout,"commands":commands.iter().map(command).collect::<Result<Vec<_>,_>>()?}));
        }
        Ok(result)
    }
    fn command_c(c: &Value) -> Result<String, String> {
        let mut fields = Vec::new();
        for (key, value) in c.as_object().ok_or("驱动配置不是对象")? {
            let value = match key.as_str() {
                "purpose" => format!("DRIVER_PURPOSE_{}", text(value).to_uppercase()),
                "mode" => format!("DRIVER_{}", text(value).to_uppercase()),
                "value_type" => format!("DRIVER_VALUE_{}", text(value).to_uppercase()),
                "checksum" => format!(
                    "DRIVER_CHECK_{}",
                    if value == "crc16_modbus" {
                        "MODBUS".into()
                    } else {
                        text(value).to_uppercase()
                    }
                ),
                "scale" | "offset" => modules::c_value(value, false)?,
                "request" | "header" | "footer" => format!(
                    "{{{}}}",
                    if array(value).is_empty() {
                        "0".into()
                    } else {
                        array(value)
                            .iter()
                            .map(Value::to_string)
                            .collect::<Vec<_>>()
                            .join(",")
                    }
                ),
                _ => value.to_string(),
            };
            fields.push(format!(".{key}={value}"));
        }
        for key in ["request", "header", "footer"] {
            fields.push(format!(".{key}_length={}", array(&c[key]).len()));
        }
        Ok(format!("{{{}}}", fields.join(",")))
    }
    pub fn render_from_sources(
        project: &Value,
        header: String,
        mut source: String,
    ) -> Result<(String, String), String> {
        let descriptors = descriptors(project)?;
        let structures = contracts::structures(project, "hw-drivers")?
            .into_iter()
            .map(contracts::render)
            .collect::<Result<Vec<_>, _>>()?
            .join("\n");
        let header = header.replace("@CONTRACTS@", &structures);
        source.push_str("\nconst DriverConfig driver_config[DRIVER_CHANNELS] = {\n");
        let rows=descriptors.iter().map(|d|{if d["enabled"]!=true{return Ok("    {.enabled=false}".to_string());}Ok(format!("    {{.enabled=true,.feedback_source={},.command_count={},.timeout_us={},.commands={{{}}}}}",d["feedback_source"],d["command_count"],d["timeout_us"],array(&d["commands"]).iter().map(command_c).collect::<Result<Vec<_>,String>>()?.join(",")))}).collect::<Result<Vec<_>,String>>()?;
        source.push_str(&rows.join(",\n"));
        source.push_str("\n};\n");
        Ok((header, source))
    }
}

pub(crate) mod gate_driver {
    use crate::generator::{array, text};
    use serde_json::{Value, json};

    pub fn is_drv8353(project: &Value) -> bool {
        matches!(text(&project["instances"]["hw-drivers"]["parameters"]["gateDriverModel"]),
            "DRV8353" | "DRV8353S")
    }

    fn number(value: &Value) -> Option<u32> {
        value.as_u64().and_then(|n| n.try_into().ok())
            .or_else(|| value.as_f64().filter(|v| v.is_finite() && *v >= 0. && v.fract() == 0.)
                .and_then(|v| u32::try_from(v as u64).ok()))
            .or_else(|| value.as_str().and_then(|v| v.parse().ok()))
    }

    fn code(value: &Value, options: &[u32], label: &str) -> Result<u32, String> {
        number(value).and_then(|n| options.iter().position(|v| *v == n))
            .map(|index| index as u32).ok_or_else(|| format!("DRV8353 的{label}未配置或不受支持"))
    }

    pub fn source(project: &Value) -> Result<String, String> {
        if !is_drv8353(project) { return Ok(String::new()); }
        let parameters = &project["instances"]["hw-drivers"]["parameters"];
        let resources = array(&project["instances"]["hw-peripherals"]["parameters"]["resources"]);
        let resource = resources.iter().find(|r| r["id"] == parameters["gateDriverResource"])
            .ok_or("DRV8353 未绑定 SPI 外设")?;
        let pins = &resource["pins"];
        if project["target"]["board"] != "NEO"
            || abd_core::configuration::canonical_mcu(project["target"]["mcu"].as_str().unwrap_or(""))
                != "STM32H745"
            ||
            parameters["gateDriverEnablePin"] != "PE1" || parameters["gateDriverEnableLevel"] != "high" ||
            parameters["gateDriverInterface"] != "spi" || resource["kind"] != "spi" ||
            resource["instance"] != "SPI2" || pins["SCK"] != "PB13" ||
            pins["MISO"] != "PB14" || pins["MOSI"] != "PB15" ||
            (pins["NSS"] != "PB12" && pins["CS"] != "PB12") ||
            number(&resource["settings"]["mode"]) != Some(1) ||
            number(&resource["settings"]["wordBits"]) != Some(16)
        {
            return Err("NEO 的 DRV8353 需要 PE1 高电平使能, SPI2/PB12–PB15, 模式 1, 16 位传输".into());
        }
        let clock = number(&resource["settings"]["clockHz"]).ok_or("DRV8353 SPI 时钟未配置")?;
        let divider = [2, 4, 8, 16, 32, 64, 128, 256].into_iter()
            .find(|divider| 100_000_000 / divider == clock && clock <= 5_000_000)
            .ok_or("DRV8353 SPI 时钟必须是 100 MHz 的有效分频且不超过 5 MHz")?;
        let source = [50,50,100,150,300,350,400,450,550,600,650,700,850,900,950,1000];
        let sink = [100,100,200,300,600,700,800,900,1100,1200,1300,1400,1700,1800,1900,2000];
        let high = code(&parameters["gateDriverSourceHighMa"], &source, "高侧拉电流")? * 16 +
            code(&parameters["gateDriverSinkHighMa"], &sink, "高侧灌电流")?;
        let low = 0x700 + code(&parameters["gateDriverSourceLowMa"], &source, "低侧拉电流")? * 16 +
            code(&parameters["gateDriverSinkLowMa"], &sink, "低侧灌电流")?;
        let default = |name: &str, fallback: u32| parameters.get(name).cloned().unwrap_or(json!(fallback));
        let deadtime = code(&default("gateDriverDeadtimeNs", 100), &[50,100,200,400], "死区")?;
        let deglitch = code(&default("gateDriverDeglitchUs", 2), &[1,2,4,8], "过流消隐时间")?;
        let voltage = code(&default("gateDriverVdsMv", 600),
            &[60,70,80,90,100,200,300,400,500,600,700,800,900,1000,1500,2000], "过流压降")?;
        let driver = crate::model::active_equipment(project, "drivers");
        let gain = code(&driver["currentAmplifierGain"], &[5,10,20,40], "采样放大倍数")?;
        let overcurrent = (deadtime << 8) | (deglitch << 4) | voltage;
        let amplifier = 0x203 | (gain << 6);
        Ok(format!("#include \"drv8353.h\"\n\nconst Drv8353Config drv8353_config = {{\n    .spi = {{.instance = 2u, .mode = 1u, .alternate = 5u, .clock_port = 2u, .clock_pin = 13u, .input_port = 2u, .input_pin = 14u, .output_port = 2u, .output_pin = 15u, .select_port = 2u, .select_pin = 12u, .divider = {divider}u}},\n    .control = 0x480u, .high_side = {high}u, .low_side = {low}u, .overcurrent = {overcurrent}u, .amplifier = {amplifier}u\n}};\n\n"))
    }
}
