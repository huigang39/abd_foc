use crate::configuration;
use serde_json::{Value, json};

pub(crate) fn supported(project: &Value) -> bool {
    project["target"]["board"] == "NEO"
        && configuration::canonical_mcu(project["target"]["mcu"].as_str().unwrap_or(""))
            == "STM32H745"
}

pub(crate) fn is_yita(project: &Value) -> bool {
    project["target"]["board"] == "YTD-DRV-HPMMAIN62H-V101"
        && configuration::canonical_mcu(project["target"]["mcu"].as_str().unwrap_or(""))
            == "HPM5E3Y"
}

pub(crate) fn hpm_number(pin: &str) -> Option<(u8, u8)> {
    let rest = pin.strip_prefix('P')?;
    let letter = *rest.as_bytes().first()?;
    if !(b'A'..=b'F').contains(&letter) {
        return None;
    }
    let n = rest[1..].parse::<u8>().ok()?;
    (n < 32).then_some((letter - b'A' + 1, n))
}

pub(crate) fn encode_hpm_pin(pin: &str) -> Option<u32> {
    let (port, num) = hpm_number(pin)?;
    Some((u32::from(port) << 5) | u32::from(num))
}

pub(crate) fn encode_hpm_adc(ch: u8, port: u8, pin: u8) -> u32 {
    (u32::from(ch) << 8) | (u32::from(port) << 5) | u32::from(pin)
}

pub(crate) fn sdo_hpm_adc_options() -> serde_json::Map<String, Value> {
    [
        (2u8, 6u8, 21u8, "PF21 · IN2"),
        (3, 6, 20, "PF20 · IN3"),
        (4, 6, 29, "PF29 · IN4"),
        (5, 6, 28, "PF28 · IN5"),
        (6, 6, 30, "PF30 · IN6"),
        (7, 6, 31, "PF31 · IN7"),
    ]
    .into_iter()
    .map(|(ch, port, pin, label)| (encode_hpm_adc(ch, port, pin).to_string(), json!(label)))
    .collect()
}

pub(crate) fn sdo_hpm_pwm_pin_options(slot: usize) -> serde_json::Map<String, Value> {
    let mut map = serde_json::Map::new();
    if slot < 6 {
        let code = (5u32 << 5) | (slot as u32);
        map.insert(code.to_string(), json!(format!("PE0{slot}")));
    }
    map
}

pub(crate) fn sdo_hpm_gpio_options() -> serde_json::Map<String, Value> {
    let mut map = serde_json::Map::new();
    if let Some(code) = encode_hpm_pin("PF06") {
        map.insert(code.to_string(), json!("PF06"));
    }
    map
}

pub(crate) fn sdo_hpm_uart_pin_options(
    instance: u32,
    signal: &str,
) -> serde_json::Map<String, Value> {
    let mut map = serde_json::Map::new();
    let pin = match (instance, signal) {
        (0, "TX") => Some("PC00"),
        (0, "RX") => Some("PC01"),
        (0, "DE") => Some("PC02"),
        (4, "TX") => Some("PC16"),
        (4, "RX") => Some("PC17"),
        (4, "DE") => Some("PC18"),
        _ => None,
    };
    if let Some(name) = pin
        && let Some(code) = encode_hpm_pin(name)
    {
        map.insert(code.to_string(), json!(name));
    }
    map
}

fn resources(p: &Value) -> &[Value] {
    configuration::items(&p["instances"]["hw-peripherals"]["parameters"]["resources"])
}

pub(crate) fn number(pin: &str) -> Option<(u8, u8)> {
    let name = pin.strip_suffix("_C").unwrap_or(pin);
    let rest = name.strip_prefix('P')?;
    let letter = *rest.as_bytes().first()?;
    if !(b'A'..=b'H').contains(&letter) {
        return None;
    }
    let n = rest[1..].parse::<u8>().ok()?;
    (n < 16).then_some((letter - b'A' + 1, n))
}

pub(crate) fn encode_pin(pin: &str) -> Option<u32> {
    let (port, num) = number(pin)?;
    Some((u32::from(port) << 4) | u32::from(num))
}

pub(crate) fn encode_adc(ch: u8, port: u8, pin: u8) -> u32 {
    (u32::from(ch) << 8) | (u32::from(port) << 4) | u32::from(pin)
}

fn pin_is_reserved(pin: &str) -> bool {
    matches!(
        pin,
        "PA13" | "PA14" | "PB3" | "PC14" | "PC15" | "PH0" | "PH1"
    )
}

pub(crate) fn pwm_signals(instance: &str) -> Option<&'static [&'static str; 6]> {
    static HRTIM: [&str; 6] = ["A1", "A2", "B1", "B2", "C1", "C2"];
    static TIM: [&str; 6] = ["CH1", "CH1N", "CH2", "CH2N", "CH3", "CH3N"];
    match instance {
        "HRTIM1" => Some(&HRTIM),
        "TIM1" | "TIM8" => Some(&TIM),
        _ => None,
    }
}

pub(crate) fn pwm_timer_code(instance: &str) -> Option<u32> {
    match instance {
        "HRTIM1" => Some(0),
        "TIM1" => Some(1),
        "TIM8" => Some(8),
        _ => None,
    }
}

pub(crate) fn pwm_timer(project: &Value) -> String {
    if is_yita(project) {
        return "PWM0".to_owned();
    }
    if !supported(project) {
        return String::new();
    }
    resources(project)
        .iter()
        .find(|r| r["preset"] == "pwm" || r["kind"] == "pwm")
        .and_then(|r| r["instance"].as_str())
        .filter(|inst| pwm_timer_code(inst).is_some())
        .unwrap_or("HRTIM1")
        .to_owned()
}

pub(crate) fn pwm_timer_options(project: &Value) -> Vec<Value> {
    if is_yita(project) {
        return vec![json!({"value": "PWM0", "label": "PWM0"})];
    }
    if supported(project) {
        return vec![
            json!({"value": "HRTIM1", "label": "HRTIM1"}),
            json!({"value": "TIM1", "label": "TIM1"}),
            json!({"value": "TIM8", "label": "TIM8"}),
        ];
    }
    Vec::new()
}

pub(crate) fn pwm_timer_name(code: u32) -> Option<&'static str> {
    match code {
        0 => Some("HRTIM1"),
        1 => Some("TIM1"),
        8 => Some("TIM8"),
        _ => None,
    }
}

pub(crate) fn pwm_pin_label_for_timer(timer: u32, slot: usize) -> Option<String> {
    let inst = pwm_timer_name(timer)?;
    let sig = pwm_signals(inst)?.get(slot)?;
    Some(format!("{inst} {sig}"))
}

pub(crate) fn sdo_pwm_pin_options_for_timer(
    timer: u32,
    slot: usize,
) -> serde_json::Map<String, Value> {
    let Some(inst) = pwm_timer_name(timer) else {
        return serde_json::Map::new();
    };
    let Some(sig) = pwm_signals(inst).and_then(|sigs| sigs.get(slot)) else {
        return serde_json::Map::new();
    };
    sdo_route_pin_options(inst, sig)
}

pub(crate) fn sdo_adc_options(instance: &str) -> serde_json::Map<String, Value> {
    let mut pairs: Vec<(u32, String)> = route(instance)
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(role, list)| {
            let ch = role.strip_prefix("INP")?.parse::<u8>().ok()?;
            if ch >= 20 {
                return None;
            }
            Some((ch, role.as_str(), list))
        })
        .flat_map(|(ch, role, list)| {
            configuration::items(list)
                .iter()
                .filter_map(Value::as_str)
                .filter(|pin| !pin_is_reserved(pin))
                .filter_map(move |pin| {
                    let (port, num) = number(pin)?;
                    Some((encode_adc(ch, port, num), format!("{pin} · {role}")))
                })
        })
        .collect();
    pairs.sort_by_key(|(code, _)| *code);
    pairs.dedup_by_key(|(code, _)| *code);
    pairs
        .into_iter()
        .map(|(code, label)| (code.to_string(), json!(label)))
        .collect()
}

pub(crate) fn sdo_gpio_options() -> serde_json::Map<String, Value> {
    let mut pairs: Vec<(u32, String)> = route("GPIO")
        .get("IO")
        .map(configuration::items)
        .unwrap_or(&[])
        .iter()
        .filter_map(Value::as_str)
        .filter(|pin| !pin.ends_with("_C") && !pin_is_reserved(pin))
        .filter_map(|pin| Some((encode_pin(pin)?, pin.to_owned())))
        .collect();
    pairs.sort_by_key(|(code, _)| *code);
    pairs.dedup_by_key(|(code, _)| *code);
    pairs
        .into_iter()
        .map(|(code, label)| (code.to_string(), json!(label)))
        .collect()
}

pub(crate) fn sdo_route_pin_options(
    instance: &str,
    signal: &str,
) -> serde_json::Map<String, Value> {
    let requested = if signal == "CS" { "NSS" } else { signal };
    let mut pairs: Vec<(u32, String)> = route(instance)
        .get(requested)
        .map(configuration::items)
        .unwrap_or(&[])
        .iter()
        .filter_map(Value::as_str)
        .filter(|pin| !pin.ends_with("_C") && !pin_is_reserved(pin))
        .filter_map(|pin| Some((encode_pin(pin)?, pin.to_owned())))
        .collect();
    pairs.sort_by_key(|(code, _)| *code);
    pairs.dedup_by_key(|(code, _)| *code);
    pairs
        .into_iter()
        .map(|(code, label)| (code.to_string(), json!(label)))
        .collect()
}

fn pin_sdo_slot(resource: &Value, group: &str, signal: &str) -> Option<String> {
    let instance = resource["instance"].as_str().unwrap_or("");
    let name = resource["name"].as_str().unwrap_or("");
    match group {
        "current" => match instance {
            "ADC1" => Some("$pin/current/0".into()),
            "ADC2" => Some("$pin/current/1".into()),
            "ADC3" => Some("$pin/current/2".into()),
            _ => None,
        },
        "voltage" => match resource["preset"].as_str() {
            Some("bus-voltage") => Some("$pin/voltage/bus".into()),
            Some("terminal-voltage") => match instance {
                "ADC3" => Some("$pin/voltage/u".into()),
                "ADC1" => Some("$pin/voltage/v".into()),
                "ADC2" => Some("$pin/voltage/w".into()),
                _ => None,
            },
            _ => None,
        },
        "temperature" => match (name, instance) {
            ("驱动板温度", "ADC2") => Some("$pin/temperature/0".into()),
            (_, "ADC1") => Some("$pin/temperature/1".into()),
            _ => None,
        },
        "pwm" => match signal {
            "A1" | "CH1" => Some("$pin/pwm/0".into()),
            "A2" | "CH1N" => Some("$pin/pwm/1".into()),
            "B1" | "CH2" => Some("$pin/pwm/2".into()),
            "B2" | "CH2N" => Some("$pin/pwm/3".into()),
            "C1" | "CH3" => Some("$pin/pwm/4".into()),
            "C2" | "CH3N" => Some("$pin/pwm/5".into()),
            _ => None,
        },
        "gate" => {
            let norm = if signal == "CS" { "NSS" } else { signal };
            matches!(norm, "SCK" | "NSS" | "MOSI" | "MISO").then(|| format!("$pin/gate/{norm}"))
        }
        "encoder" => matches!(signal, "TX" | "RX" | "DE").then(|| format!("$pin/encoder/{signal}")),
        "torque" => matches!(signal, "TX" | "RX" | "DE").then(|| format!("$pin/torque/{signal}")),
        _ => None,
    }
}

fn route(instance: &str) -> Value {
    configuration::items(&configuration::mcu_definition("STM32H745")["routes"])
        .iter()
        .find(|r| r["instance"] == instance)
        .map(|r| r["pins"].clone())
        .unwrap_or(Value::Null)
}

struct PinUsage<'a> {
    ethercat: bool,
    owners: Vec<(&'a str, Option<&'a str>, &'a str)>,
}

impl<'a> PinUsage<'a> {
    fn new(project: &'a Value) -> Self {
        let mut owners = Vec::new();
        for resource in resources(project) {
            let id = resource["id"].as_str();
            if let Some(pins) = resource["pins"].as_object() {
                for (signal, pin) in pins {
                    if let Some(pin) = pin.as_str() {
                        owners.push((pin, id, signal.as_str()));
                    }
                }
            }
        }
        Self {
            ethercat: crate::communication::enabled(project, "ethercat"),
            owners,
        }
    }

    fn usable(&self, id: &str, signal: &str, pin: &str) -> bool {
        if number(pin).is_none()
            || matches!(
                pin,
                "PA13" | "PA14" | "PB3" | "PH0" | "PH1" | "PC14" | "PC15"
            )
        {
            return false;
        }
        if self.ethercat
            && matches!(
                pin,
                "PE0" | "PH8" | "PC9" | "PC11" | "PB2" | "PE7" | "PE8" | "PE9" | "PE10"
            )
        {
            return false;
        }
        !self
            .owners
            .iter()
            .any(|&(other, owner, name)| other == pin && (owner != Some(id) || name != signal))
    }
}

fn gate_resource(p: &Value) -> Option<&Value> {
    let pin = &p["instances"]["hw-drivers"]["parameters"]["gateDriverEnablePin"];
    let list = resources(p);
    list.iter()
        .find(|r| {
            r["kind"] == "gpio"
                && pin.as_str().is_some_and(|s| !s.is_empty())
                && r["pins"]["IO"] == *pin
        })
        .or_else(|| {
            list.iter().find(|r| {
                r["kind"] == "gpio"
                    && matches!(r["id"].as_str(), Some("GATE_ENABLE" | "GATE_DISABLE"))
            })
        })
        .or_else(|| {
            list.iter()
                .find(|r| r["kind"] == "gpio" && r["pins"]["IO"].is_string())
        })
}

fn is_gate_resource(p: &Value, r: &Value) -> bool {
    gate_resource(p).is_some_and(|g| g["id"] == r["id"])
}

fn routes(project: &Value, resource: &Value, signal: &str) -> std::vec::IntoIter<(String, String)> {
    let instance = resource["instance"].as_str().unwrap_or("");
    let adc = resource["kind"] == "adc";
    let gate = resource["kind"] == "gpio"
        && (is_gate_resource(project, resource) || gate_resource(project).is_none());
    let pwm = (resource["preset"] == "pwm" || resource["kind"] == "pwm")
        && pwm_timer_code(instance).is_some();
    let supported = adc || gate || pwm || matches!(instance, "USART2" | "USART3" | "SPI2");
    let requested = if signal == "CS" { "NSS" } else { signal };
    let route_val = supported.then(|| route(instance));
    let pins = route_val.as_ref().and_then(Value::as_object);
    let pairs: Vec<(String, String)> = pins
        .into_iter()
        .flatten()
        .filter(|(role, _)| {
            if adc {
                role.strip_prefix("INP")
                    .and_then(|s| s.parse::<u8>().ok())
                    .is_some_and(|ch| ch < 20)
            } else {
                role.as_str() == requested
            }
        })
        .flat_map(|(role, list)| {
            configuration::items(list)
                .iter()
                .filter_map(Value::as_str)
                .filter(|pin| adc || !pin.ends_with("_C"))
                .map(move |pin| (role.clone(), pin.to_owned()))
        })
        .collect();
    pairs.into_iter()
}

fn choices(project: &Value, usage: &PinUsage, resource: &Value, signal: &str) -> Vec<Value> {
    let id = resource["id"].as_str().unwrap_or("");
    let adc = resource["kind"] == "adc";
    let mut options: Vec<_> = routes(project, resource, signal)
        .filter(|(_, pin)| usage.usable(id, signal, pin))
        .collect();
    options.sort_by_key(|(_, pin)| number(pin));
    options
        .into_iter()
        .map(|(role, pin)| {
            let label = if adc {
                format!("{pin} · {role}")
            } else {
                pin.to_owned()
            };
            json!({"value": pin, "label": label, "signal": role})
        })
        .collect()
}

fn pin_group(resource: &Value, drivers: &Value) -> &'static str {
    match resource["preset"].as_str() {
        Some("phase-current") => return "current",
        Some("bus-voltage" | "terminal-voltage") => return "voltage",
        Some("temperature") => return "temperature",
        Some("pwm") => return "pwm",
        _ => {}
    }
    for (binding, group) in [
        ("gateDriverResource", "gate"),
        ("motorEncoderResource", "encoder"),
        ("outputEncoderResource", "encoder"),
        ("torqueSensorResource", "torque"),
    ] {
        if let Some(id) = drivers[binding].as_str().filter(|s| !s.is_empty())
            && (resource["id"] == id || resource["instance"] == id)
        {
            return group;
        }
    }
    match resource["kind"].as_str() {
        Some("pwm") => "pwm",
        Some("canfd" | "can") => "canfd",
        _ => "board",
    }
}

fn hpm_pin_sdo_slot(resource: &Value, group: &str, signal: &str) -> Option<String> {
    let id = resource["id"].as_str().unwrap_or("");
    match group {
        "current" => match id {
            "iu" => Some("$pin/current/0".into()),
            "iv" => Some("$pin/current/1".into()),
            "iw" => Some("$pin/current/2".into()),
            _ => None,
        },
        "voltage" if resource["preset"].as_str() == Some("bus-voltage") => {
            Some("$pin/voltage/bus".into())
        }
        "temperature" => match id {
            "inverter-temperature" => Some("$pin/temperature/0".into()),
            "motor-temperature" => Some("$pin/temperature/1".into()),
            _ => None,
        },
        "pwm" => match signal {
            "P0" => Some("$pin/pwm/0".into()),
            "P1" => Some("$pin/pwm/1".into()),
            "P2" => Some("$pin/pwm/2".into()),
            "P3" => Some("$pin/pwm/3".into()),
            "P4" => Some("$pin/pwm/4".into()),
            "P5" => Some("$pin/pwm/5".into()),
            _ => None,
        },
        "encoder" => matches!(signal, "TX" | "RX" | "DE").then(|| format!("$pin/encoder/{signal}")),
        _ => None,
    }
}

pub(crate) fn fields(p: &Value, rows: &[Value]) -> Vec<Value> {
    let drivers = &p["instances"]["hw-drivers"]["parameters"];
    if is_yita(p) {
        let mut fields = Vec::new();
        for r in resources(p) {
            let Some(pins) = r["pins"].as_object() else {
                continue;
            };
            let Some(id) = r["id"].as_str() else { continue };
            let instance = r["instance"].as_str().unwrap_or("");
            let name = r["name"].as_str().unwrap_or(id);
            let group = pin_group(r, drivers);
            let ordered_keys: Vec<String> = if group == "pwm" {
                ["P0", "P1", "P2", "P3", "P4", "P5"]
                    .into_iter()
                    .filter(|s| pins.contains_key(*s))
                    .map(str::to_owned)
                    .collect()
            } else if group == "encoder" {
                ["TX", "RX", "DE"]
                    .into_iter()
                    .filter(|s| pins.contains_key(*s))
                    .map(str::to_owned)
                    .collect()
            } else {
                pins.keys().cloned().collect()
            };
            for signal in &ordered_keys {
                let raw = pins[signal].as_str().unwrap_or("");
                let label = if r["kind"] == "adc" {
                    format!("{name} {instance}")
                } else if group == "encoder" {
                    signal.to_owned()
                } else {
                    format!("{instance} {signal}")
                };
                let value = if r["kind"] == "adc" {
                    format!("{raw} · {signal}")
                } else {
                    raw.to_owned()
                };
                let mut entry = json!({
                    "group": group, "key": format!("{id}/{signal}"), "op": "set_peripheral_pin",
                    "label": label, "type": "string",
                    "value": value, "disabled": true, "options": []
                });
                if let Some(slot) = hpm_pin_sdo_slot(r, group, signal) {
                    entry["sdoSlot"] = json!(slot);
                }
                fields.push(entry);
            }
        }
        return fields;
    }
    if !supported(p) {
        return rows.iter().map(|r| json!({
            "group": pin_group(r, drivers), "label": r["name"], "type": "string",
            "value": format!("{}  {}", r["instance"].as_str().unwrap_or(""), r["pinsText"].as_str().unwrap_or("")),
            "disabled": true
        })).collect();
    }
    let usage = PinUsage::new(p);
    let mut fields = vec![];
    for r in resources(p) {
        let Some(pins) = r["pins"].as_object() else {
            continue;
        };
        let Some(id) = r["id"].as_str() else { continue };
        let instance = r["instance"].as_str().unwrap_or("");
        let name = r["name"].as_str().unwrap_or(id);
        if instance == "GPIO" && is_gate_resource(p, r) {
            continue;
        }
        let group = pin_group(r, drivers);
        let ordered_keys: Vec<String> = if group == "pwm" {
            if let Some(sigs) = pwm_signals(instance) {
                sigs.iter()
                    .filter(|s| pins.contains_key(**s))
                    .map(|s| (*s).to_owned())
                    .collect()
            } else {
                pins.keys().cloned().collect()
            }
        } else {
            pins.keys().cloned().collect()
        };
        for signal in &ordered_keys {
            let v = &pins[signal];
            let options = choices(p, &usage, r, signal);
            let fixed = options.is_empty() || (options.len() == 1 && options[0]["value"] == *v);
            let label = if r["kind"] == "adc" {
                format!("{name} {instance}")
            } else if matches!(group, "encoder" | "torque") {
                signal.to_owned()
            } else {
                format!("{instance} {signal}")
            };
            let mut entry = json!({
                "group": group, "key": format!("{id}/{signal}"), "op": "set_peripheral_pin",
                "label": label, "type": if fixed { "string" } else { "select" },
                "value": v, "disabled": fixed, "options": options
            });
            if let Some(slot) = pin_sdo_slot(r, group, signal) {
                entry["sdoSlot"] = json!(slot);
            }
            fields.push(entry);
        }
    }
    fields
}

pub(crate) fn gate_options(p: &Value) -> Vec<Value> {
    let usage = PinUsage::new(p);
    if let Some(r) = gate_resource(p) {
        return choices(p, &usage, r, "IO");
    }
    let fallback = json!({
        "id": "GATE_ENABLE",
        "kind": "gpio",
        "instance": "GPIO",
        "pins": { "IO": "" }
    });
    choices(p, &usage, &fallback, "IO")
}

pub(crate) fn set_pin(p: &mut Value, key: &str, pin: &Value) -> Result<(), String> {
    if !supported(p) {
        return Err("当前驱动板未提供引脚重映射".into());
    }
    let (id, signal) = key.rsplit_once('/').ok_or("引脚标识不正确")?;
    let (idx, r) = resources(p)
        .iter()
        .enumerate()
        .find(|(_, r)| r["id"] == id && r["pins"][signal].is_string())
        .ok_or("未找到外设引脚")?;
    let role = pin
        .as_str()
        .filter(|pad| PinUsage::new(p).usable(id, signal, pad))
        .and_then(|pad| routes(p, r, signal).find(|(_, candidate)| candidate == pad))
        .map(|(role, _)| role)
        .ok_or("该引脚已占用或不支持此信号")?;
    let adc = r["kind"] == "adc";
    let gate = r["kind"] == "gpio";
    let pins = &mut p["instances"]["hw-peripherals"]["parameters"]["resources"][idx]["pins"];
    if adc {
        *pins = json!({(role):pin});
    } else {
        pins[signal] = pin.clone();
    }
    if gate {
        p["instances"]["hw-drivers"]["parameters"]["gateDriverEnablePin"] = pin.clone();
    }
    Ok(())
}

pub(crate) fn set_pwm_timer(p: &mut Value, timer: &str) -> Result<(), String> {
    if is_yita(p) {
        return if timer == "PWM0" {
            Ok(())
        } else {
            Err("当前驱动板不支持切换 PWM 定时器".into())
        };
    }
    if !supported(p) {
        return Err("当前驱动板不支持切换 PWM 定时器".into());
    }
    let signals = pwm_signals(timer).ok_or("不支持的 PWM 定时器")?;
    let idx = resources(p)
        .iter()
        .position(|r| r["preset"] == "pwm" || r["kind"] == "pwm")
        .ok_or("未找到 PWM 外设资源")?;
    let id = resources(p)[idx]["id"].as_str().unwrap_or("PWM").to_owned();
    let defaults: [&str; 6] = match timer {
        "HRTIM1" => ["PC6", "PC7", "PC8", "PA8", "PA9", "PA10"],
        "TIM1" => ["PA8", "PA7", "PA9", "PB14", "PA10", "PB1"],
        "TIM8" => ["PC6", "PH13", "PC7", "PH14", "PC8", "PH15"],
        _ => return Err("不支持的 PWM 定时器".into()),
    };
    let usage = PinUsage::new(p);
    let route_pins = route(timer);
    let mut picked = serde_json::Map::new();
    let mut chosen_pads: Vec<String> = Vec::new();
    for (&sig, &fallback) in signals.iter().zip(defaults.iter()) {
        let candidates: Vec<&str> = route_pins
            .get(sig)
            .map(configuration::items)
            .unwrap_or(&[])
            .iter()
            .filter_map(Value::as_str)
            .filter(|pin| !pin.ends_with("_C"))
            .collect();
        let selected = std::iter::once(fallback)
            .chain(candidates.iter().copied())
            .find(|&pin| {
                candidates.contains(&pin)
                    && usage.usable(&id, sig, pin)
                    && !chosen_pads.iter().any(|used| used == pin)
            })
            .unwrap_or(fallback);
        chosen_pads.push(selected.to_owned());
        picked.insert(sig.to_owned(), json!(selected));
    }
    if let Some(arr) = p["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut() {
        arr[idx]["instance"] = json!(timer);
        arr[idx]["pins"] = Value::Object(picked);
        for res in arr.iter_mut() {
            if matches!(
                res["preset"].as_str(),
                Some("phase-current" | "bus-voltage" | "terminal-voltage")
            ) {
                res["settings"]["trigger"] = json!(timer);
            }
        }
    }
    Ok(())
}

pub(crate) fn set_gate(p: &mut Value, pin: &Value) -> Result<(), String> {
    let id = if let Some(gate) = gate_resource(p) {
        gate["id"]
            .as_str()
            .ok_or("栅极驱动使能资源无效")?
            .to_owned()
    } else {
        let is_high = p["instances"]["hw-drivers"]["parameters"]["gateDriverEnableLevel"] == "high";
        let id = if is_high {
            "GATE_ENABLE"
        } else {
            "GATE_DISABLE"
        };
        let entry = json!({
            "id": id,
            "name": if is_high { "栅极使能" } else { "栅极禁止" },
            "kind": "gpio",
            "instance": "GPIO",
            "pins": { "IO": "" },
            "settings": {
                "direction": "output",
                "pull": "none",
                "initialLevel": if is_high { "low" } else { "high" }
            }
        });
        if let Some(arr) =
            p["instances"]["hw-peripherals"]["parameters"]["resources"].as_array_mut()
        {
            arr.push(entry);
        } else {
            p["instances"]["hw-peripherals"]["parameters"]["resources"] = json!([entry]);
        }
        id.to_owned()
    };
    let key = format!("{id}/IO");
    set_pin(p, &key, pin)
}

pub(crate) fn valid(p: &Value, r: &Value) -> bool {
    let Some(pins) = r["pins"].as_object() else {
        return false;
    };
    let usage = PinUsage::new(p);
    let id = r["id"].as_str().unwrap_or("");
    !pins.is_empty()
        && pins.iter().all(|(signal, value)| {
            value.as_str().is_some_and(|pin| {
                usage.usable(id, signal, pin)
                    && routes(p, r, signal).any(|(role, candidate)| {
                        candidate == pin && (r["kind"] != "adc" || role == *signal)
                    })
            })
        })
}

pub(crate) fn adc_pin(p: &Value, r: &Value) -> Option<(u8, u8, u8)> {
    let pins = r["pins"].as_object()?;
    if pins.len() != 1 || r["kind"] != "adc" || !valid(p, r) {
        return None;
    }
    let (signal, pad) = pins.iter().next()?;
    let ch = signal.strip_prefix("INP")?.parse::<u8>().ok()?;
    let (port, pin) = number(pad.as_str()?)?;
    Some((ch, port, pin))
}

#[derive(Default)]
pub(crate) struct AdcPins {
    pub channels: [u8; 6],
    pub ports: [u8; 6],
    pub pins: [u8; 6],
}
impl AdcPins {
    pub fn assign(&mut self, p: &Value, r: &Value, index: usize) -> bool {
        let Some((ch, port, pin)) = adc_pin(p, r) else {
            return false;
        };
        self.channels[index] = ch;
        self.ports[index] = port;
        self.pins[index] = pin;
        true
    }
}
