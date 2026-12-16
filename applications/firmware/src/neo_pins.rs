//! NEO 外设引脚。编辑器和生成器共享同一份 MCU 路由、占用和端口编号规则。
use crate::configuration;
use serde_json::{Value, json};

pub(crate) fn supported(project: &Value) -> bool {
    project["target"]["board"] == "NEO"
        && configuration::canonical_mcu(project["target"]["mcu"].as_str().unwrap_or(""))
            == "STM32H745"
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

fn route(instance: &str) -> &'static Value {
    configuration::items(&configuration::mcu_definition("STM32H745")["routes"])
        .iter()
        .find(|r| r["instance"] == instance)
        .map(|r| &r["pins"])
        .unwrap_or(&Value::Null)
}

/// One pin can already have multiple owners in an imported, invalid project.
/// Keep all owners so that editing one of them cannot hide a conflict.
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

// Both the editor and validator use the same MCU routes. Validation can stop at
// the selected pin without building, labelling and sorting the whole menu.
fn routes<'a>(
    project: &Value,
    resource: &Value,
    signal: &'a str,
) -> impl Iterator<Item = (&'static str, &'static str)> + 'a {
    let instance = resource["instance"].as_str().unwrap_or("");
    let adc = resource["kind"] == "adc";
    let gate = resource["kind"] == "gpio"
        && resource["pins"]["IO"]
            == project["instances"]["hw-drivers"]["parameters"]["gateDriverEnablePin"];
    let supported = adc || gate || matches!(instance, "USART2" | "USART3" | "SPI2");
    let requested = if signal == "CS" { "NSS" } else { signal };
    let pins = supported.then(|| route(instance).as_object()).flatten();
    pins.into_iter()
        .flatten()
        .filter(move |(role, _)| {
            if adc {
                role.strip_prefix("INP")
                    .and_then(|s| s.parse::<u8>().ok())
                    .is_some_and(|ch| ch < 20)
            } else {
                role.as_str() == requested
            }
        })
        .flat_map(move |(role, list)| {
            configuration::items(list)
                .iter()
                .filter_map(Value::as_str)
                .filter(move |pin| adc || !pin.ends_with("_C"))
                .map(move |pin| (role.as_str(), pin))
        })
}

fn choices(project: &Value, usage: &PinUsage, resource: &Value, signal: &str) -> Vec<Value> {
    let id = resource["id"].as_str().unwrap_or("");
    let adc = resource["kind"] == "adc";
    let mut options: Vec<_> = routes(project, resource, signal)
        .filter(|&(_, pin)| usage.usable(id, signal, pin))
        .collect();
    options.sort_by_key(|&(_, pin)| number(pin));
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

pub(crate) fn fields(p: &Value, rows: &[Value]) -> Vec<Value> {
    let drivers = &p["instances"]["hw-drivers"]["parameters"];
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
        if instance == "GPIO" && pins.get("IO") == Some(&drivers["gateDriverEnablePin"]) {
            continue;
        }
        let group = pin_group(r, drivers);
        for (signal, v) in pins {
            let options = choices(p, &usage, r, signal);
            let fixed = options.is_empty() || (options.len() == 1 && options[0]["value"] == *v);
            let label = if r["kind"] == "adc" {
                format!("{name} {instance}")
            } else if matches!(group, "encoder" | "torque") {
                signal.to_owned()
            } else {
                format!("{instance} {signal}")
            };
            fields.push(json!({
                "group": group, "key": format!("{id}/{signal}"), "op": "set_peripheral_pin",
                "label": label, "type": if fixed { "string" } else { "select" },
                "value": v, "disabled": fixed, "options": options
            }));
        }
    }
    fields
}

pub(crate) fn gate_options(p: &Value) -> Vec<Value> {
    resources(p)
        .iter()
        .find(|r| {
            r["kind"] == "gpio"
                && r["pins"]["IO"]
                    == p["instances"]["hw-drivers"]["parameters"]["gateDriverEnablePin"]
        })
        .map(|r| choices(p, &PinUsage::new(p), r, "IO"))
        .unwrap_or_default()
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
        .and_then(|pad| routes(p, r, signal).find(|&(_, candidate)| candidate == pad))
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

pub(crate) fn set_gate(p: &mut Value, pin: &Value) -> Result<(), String> {
    let gate = resources(p)
        .iter()
        .find(|r| {
            r["kind"] == "gpio"
                && r["pins"]["IO"]
                    == p["instances"]["hw-drivers"]["parameters"]["gateDriverEnablePin"]
        })
        .ok_or("缺少栅极驱动使能资源")?;
    let key = format!("{}/IO", gate["id"].as_str().ok_or("栅极驱动使能资源无效")?);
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
                        candidate == pin && (r["kind"] != "adc" || role == signal)
                    })
            })
        })
}

// Current U/V/W, bus voltage, inverter temperature, motor temperature.
#[derive(Default)]
pub(crate) struct AdcPins {
    pub channels: [u8; 6],
    pub ports: [u8; 6],
    pub pins: [u8; 6],
}
impl AdcPins {
    pub fn assign(&mut self, p: &Value, r: &Value, index: usize) -> bool {
        let Some(pins) = r["pins"].as_object() else {
            return false;
        };
        if pins.len() != 1 || r["kind"] != "adc" || !valid(p, r) {
            return false;
        }
        let (signal, pad) = pins.iter().next().unwrap();
        let Some(ch) = signal
            .strip_prefix("INP")
            .and_then(|ch| ch.parse::<u8>().ok())
        else {
            return false;
        };
        let Some((port, pin)) = number(pad.as_str().unwrap_or("")) else {
            return false;
        };
        self.channels[index] = ch;
        self.ports[index] = port;
        self.pins[index] = pin;
        true
    }
}
