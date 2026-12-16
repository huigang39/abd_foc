use crate::generator::{array, at, catalog, contracts, modules, text};
use serde_json::{Value, json};
use std::collections::HashSet;
const SERIAL: &[&str] = &["spi", "uart", "rs485", "i2c", "ssi", "biss", "can"];
fn native_gate(p: &Value, resources: &[Value], target: &str) -> bool {
    if target != crate::generator::native::target_id() || !crate::generator::native::matches_gate(p)
    {
        return false;
    }
    let board = &crate::generator::native::expected()["instances"]["hw-peripherals"]["parameters"];
    array(&board["resources"]).iter().any(|gate| {
        gate["kind"] == "gpio"
            && gate["pins"]["IO"] == p["gateDriverEnablePin"]
            && resources.iter().any(|r| {
                r["id"] == gate["id"]
                    && r["kind"] == gate["kind"]
                    && r["pins"]["IO"] == gate["pins"]["IO"]
                    && r["settings"]["direction"] == gate["settings"]["direction"]
                    && r["settings"]["initialLevel"] == gate["settings"]["initialLevel"]
            })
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
    let native_gate = native_gate(p, resources, target)
        || if crate::generator::gate_driver::is_drv8353(project) {
            crate::generator::gate_driver::source(project)?;
            true
        } else {
            false
        };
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
            i64::from(crate::torque_sensor::FRESHNESS_US)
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
