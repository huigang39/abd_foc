use crate::generator::{array, text};
use serde_json::{Value, json};

pub const DEFAULT_SOURCE_HIGH_MA: u32 = 1000;
pub const DEFAULT_SINK_HIGH_MA: u32 = 2000;
pub const DEFAULT_SOURCE_LOW_MA: u32 = 1000;
pub const DEFAULT_SINK_LOW_MA: u32 = 2000;
pub const DEFAULT_DEADTIME_NS: u32 = 100;
pub const DEFAULT_VDS_MV: u32 = 600;
pub const DEFAULT_DEGLITCH_US: u32 = 2;

pub fn is_drv8353(project: &Value) -> bool {
    matches!(
        text(&project["instances"]["hw-drivers"]["parameters"]["gateDriverModel"]),
        "DRV8353" | "DRV8353S"
    )
}

pub fn parameter_u32(parameters: &Value, key: &str, fallback: u32) -> u32 {
    number(&parameters[key]).unwrap_or(fallback)
}

fn number(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .and_then(|n| n.try_into().ok())
        .or_else(|| {
            value
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0. && v.fract() == 0.)
                .and_then(|v| u32::try_from(v as u64).ok())
        })
        .or_else(|| value.as_str().and_then(|v| v.parse().ok()))
}

fn code(value: &Value, options: &[u32], label: &str) -> Result<u32, String> {
    number(value)
        .and_then(|n| options.iter().position(|v| *v == n))
        .map(|index| index as u32)
        .ok_or_else(|| format!("DRV8353 的{label}未配置或不受支持"))
}

pub fn default_neo_spi_pins(project: &Value) -> (u32, u32, u32, u32) {
    let parameters = &project["instances"]["hw-drivers"]["parameters"];
    let resources = array(&project["instances"]["hw-peripherals"]["parameters"]["resources"]);
    let spi = resources.iter().find(|r| {
        r["id"] == parameters["gateDriverResource"]
            || (r["kind"] == "spi" && r["instance"] == "SPI2")
    });
    let resolve = |key: &str, alt: &str, fallback: &str| {
        spi.and_then(|r| r["pins"][key].as_str().or_else(|| r["pins"][alt].as_str()))
            .filter(|s| !s.is_empty())
            .and_then(crate::neo_pins::encode_pin)
            .unwrap_or_else(|| crate::neo_pins::encode_pin(fallback).unwrap())
    };
    (
        resolve("SCK", "", "PB13"),
        resolve("NSS", "CS", "PB12"),
        resolve("MOSI", "", "PB15"),
        resolve("MISO", "", "PB14"),
    )
}

pub fn source(project: &Value) -> Result<String, String> {
    if !is_drv8353(project) {
        if !crate::neo_pins::supported(project) {
            return Ok(String::new());
        }
        let (sck, nss, mosi, miso) = default_neo_spi_pins(project);
        let driver = crate::model::active_equipment(project, "drivers");
        let gain = code(
            &driver["currentAmplifierGain"],
            &[5, 10, 20, 40],
            "采样放大倍数",
        )
        .unwrap_or(1);
        let amplifier = 0x203 | (gain << 6);
        return Ok(format!(
            "#include \"drv8353.h\"\n\nconst Drv8353Config drv8353_config = {{\n    .spi = {{.instance = 2u, .mode = 1u, .alternate = 5u, .clock_port = {}u, .clock_pin = {}u, .input_port = {}u, .input_pin = {}u, .output_port = {}u, .output_pin = {}u, .select_port = {}u, .select_pin = {}u, .divider = 64u}},\n    .control = 0x480u, .high_side = 0xffu, .low_side = 0x7ffu, .overcurrent = 0x159u, .amplifier = {amplifier}u\n}};\n\n",
            sck >> 4,
            sck & 0xf,
            miso >> 4,
            miso & 0xf,
            mosi >> 4,
            mosi & 0xf,
            nss >> 4,
            nss & 0xf,
        ));
    }
    let parameters = &project["instances"]["hw-drivers"]["parameters"];
    let resources = array(&project["instances"]["hw-peripherals"]["parameters"]["resources"]);
    let resource = resources
        .iter()
        .find(|r| r["id"] == parameters["gateDriverResource"])
        .ok_or("DRV8353 未绑定 SPI 外设")?;
    let pins = &resource["pins"];
    if project["target"]["board"] != "FFTAI"
        || crate::configuration::canonical_mcu(project["target"]["mcu"].as_str().unwrap_or(""))
            != "STM32H745"
        || parameters["gateDriverEnableLevel"] != "high"
        || parameters["gateDriverInterface"] != "spi"
        || resource["kind"] != "spi"
        || resource["instance"] != "SPI2"
        || !crate::neo_pins::valid(project, resource)
        || number(&resource["settings"]["mode"]) != Some(1)
        || number(&resource["settings"]["wordBits"]) != Some(16)
    {
        return Err("FFTAI 的 DRV8353 需要 高电平使能, SPI2 有效引脚, 模式 1, 16 位传输".into());
    }
    let pin = |key: &str| {
        crate::neo_pins::number(pins[key].as_str().unwrap_or(""))
            .ok_or_else(|| format!("SPI2 缺少 {key} 引脚"))
    };
    let (cp, cn) = pin("SCK")?;
    let (ip, in_pin) = pin("MISO")?;
    let (op, on) = pin("MOSI")?;
    let (sp, sn) = pin(if pins["NSS"].is_string() { "NSS" } else { "CS" })?;
    let clock = number(&resource["settings"]["clockHz"]).ok_or("DRV8353 SPI 时钟未配置")?;
    let divider = [2, 4, 8, 16, 32, 64, 128, 256]
        .into_iter()
        .find(|divider| 100_000_000 / divider == clock && clock <= 5_000_000)
        .ok_or("DRV8353 SPI 时钟必须是 100 MHz 的有效分频且不超过 5 MHz")?;
    let source = [
        50, 50, 100, 150, 300, 350, 400, 450, 550, 600, 650, 700, 850, 900, 950, 1000,
    ];
    let sink = [
        100, 100, 200, 300, 600, 700, 800, 900, 1100, 1200, 1300, 1400, 1700, 1800, 1900, 2000,
    ];
    let high = code(&parameters["gateDriverSourceHighMa"], &source, "高侧拉电流")? * 16
        + code(&parameters["gateDriverSinkHighMa"], &sink, "高侧灌电流")?;
    let low = 0x700
        + code(&parameters["gateDriverSourceLowMa"], &source, "低侧拉电流")? * 16
        + code(&parameters["gateDriverSinkLowMa"], &sink, "低侧灌电流")?;
    let default =
        |name: &str, fallback: u32| parameters.get(name).cloned().unwrap_or(json!(fallback));
    let deadtime = code(
        &default("gateDriverDeadtimeNs", 100),
        &[50, 100, 200, 400],
        "死区",
    )?;
    let deglitch = code(
        &default("gateDriverDeglitchUs", 2),
        &[1, 2, 4, 8],
        "过流消隐时间",
    )?;
    let voltage = code(
        &default("gateDriverVdsMv", 600),
        &[
            60, 70, 80, 90, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 1500, 2000,
        ],
        "过流压降",
    )?;
    let driver = crate::model::active_equipment(project, "drivers");
    let gain = code(
        &driver["currentAmplifierGain"],
        &[5, 10, 20, 40],
        "采样放大倍数",
    )?;
    let overcurrent = (deadtime << 8) | (deglitch << 4) | voltage;
    let amplifier = 0x203 | (gain << 6);
    Ok(format!(
        "#include \"drv8353.h\"\n\nconst Drv8353Config drv8353_config = {{\n    .spi = {{.instance = 2u, .mode = 1u, .alternate = 5u, .clock_port = {cp}u, .clock_pin = {cn}u, .input_port = {ip}u, .input_pin = {in_pin}u, .output_port = {op}u, .output_pin = {on}u, .select_port = {sp}u, .select_pin = {sn}u, .divider = {divider}u}},\n    .control = 0x480u, .high_side = {high}u, .low_side = {low}u, .overcurrent = {overcurrent}u, .amplifier = {amplifier}u\n}};\n\n"
    ))
}
