use super::{array, issue, text};
use serde_json::{Value, json};

pub fn inspect(project: &Value, issues: &mut Vec<Value>) -> Value {
    let sensors = &project["instances"]["bsp-drivers"]["parameters"];
    if sensors["torqueCapability"] != "present" {
        return json!({"enabled":false});
    }
    let mut add = |key: &str, message: &str| {
        issues.push(issue(
            "torque-binding",
            message,
            &format!("bsp-drivers.{key}"),
        ))
    };
    let model = match text(&sensors["torqueSensorModel"]).trim_start_matches("MC_TOR_SENSOR_") {
        "LD" => 1,
        "SMH" => 2,
        "KW" => 3,
        "XH" => 4,
        _ => {
            add("torqueSensorModel", "力矩传感器型号缺少协议实现。");
            0
        }
    };
    let resources = array(&project["instances"]["bsp-peripherals"]["parameters"]["resources"]);
    let resource = resources
        .iter()
        .find(|r| r["id"] == sensors["torqueSensorResource"]);
    let Some(resource) = resource else {
        add("torqueSensorResource", "请选择力矩传感器的独立 UART 外设。");
        return json!({"enabled":false});
    };
    if resource["instance"] != "USART3"
        || resource["kind"] != "uart"
        || sensors["torqueSensorInterface"] != "rs485"
        || resource["settings"]["physical"] != "rs485"
        || resource["settings"]["parity"] != "none"
        || resource["settings"]["stopBits"] != "1"
    {
        add(
            "torqueSensorResource",
            "当前力矩板级适配支持 USART3、RS485、8N1。",
        );
    }
    let pins = &resource["pins"];
    let tx = match text(&pins["TX"]) {
        "PB10" => (2, 10),
        "PC10" => (3, 10),
        "PD8" => (4, 8),
        _ => {
            add("torqueSensorResource", "USART3 TX 引脚不匹配。");
            (0, 0)
        }
    };
    let rx = match text(&pins["RX"]) {
        "PB11" => (2, 11),
        "PC11" => (3, 11),
        "PD9" => (4, 9),
        _ => {
            add("torqueSensorResource", "USART3 RX 引脚不匹配。");
            (0, 0)
        }
    };
    let de = match text(&pins["DE"]) {
        "PB14" => (2, 14),
        "PD12" => (4, 12),
        _ => {
            add("torqueSensorResource", "USART3 RS485 DE 引脚不匹配。");
            (0, 0)
        }
    };
    for other in resources.iter().filter(|r| r["id"] != resource["id"]) {
        if other["instance"] == "USART3"
            || other["pins"].as_object().is_some_and(|p| {
                p.values()
                    .any(|v| v == &pins["TX"] || v == &pins["RX"] || v == &pins["DE"])
            })
        {
            add(
                "torqueSensorResource",
                "力矩传感器外设或引脚与其他外设冲突。",
            );
        }
    }
    let baud = resource["settings"]["bitrate"].as_u64().unwrap_or(0);
    let divider = (100_000_000 + baud / 2).checked_div(baud).unwrap_or(0);
    if !(16..=65535).contains(&divider)
        || baud > 6_250_000
        || (100_000_000u64.abs_diff(baud.saturating_mul(divider)) as u128) * 100
            > (baud as u128) * (divider as u128)
        || sensors["torqueSensorBitrate"].as_u64() != Some(baud)
    {
        add(
            "torqueSensorBitrate",
            "力矩波特率须与外设一致，USART3 分频误差不得超过 1%。",
        );
    }
    let fresh = sensors["torqueSensorTimeoutUs"].as_u64().unwrap_or(0);
    if fresh == 0 || fresh >= 0x80000000 {
        add(
            "torqueSensorTimeoutUs",
            "力矩数据有效期需为 1..2^31-1 微秒。",
        );
    }
    if sensors["torqueSensorUnit"] != "nm" {
        add(
            "torqueSensorUnit",
            "内置力矩协议已换算为 N·m，请选择 N·m 输出单位。",
        );
    }

    if !array(&sensors["torqueSensorCommands"]).is_empty() {
        add(
            "torqueSensorCommands",
            "内置力矩驱动使用型号对应的协议；自定义指令尚未接入此驱动。",
        );
    }
    json!({"enabled":true,"sensor":{"model":model,"startup_delay_us":0,"retry_us":100000,"fresh_us":fresh},"uart":{"instance":3,"baud":baud,"tx_port":tx.0,"tx_pin":tx.1,"rx_port":rx.0,"rx_pin":rx.1,"rs485":true,"de_port":de.0,"de_pin":de.1}})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builtins_route_explicit_pins_and_preserve_microsecond_freshness() {
        for (name, id) in [("LD", 1), ("SMH", 2), ("KW", 3), ("XH", 4)] {
            let mut p = json!({"instances":{"bsp-drivers":{"parameters":{"torqueCapability":"present","torqueSensorModel":format!("MC_TOR_SENSOR_{name}"),"torqueSensorInterface":"rs485","torqueSensorResource":"torque","torqueSensorBitrate":115200,"torqueSensorTimeoutUs":1234,"torqueSensorUnit":"nm","torqueSensorCommands":[]}},"bsp-peripherals":{"parameters":{"resources":[{"id":"torque","kind":"uart","instance":"USART3","pins":{"TX":"PD8","RX":"PD9","DE":"PD12"},"settings":{"physical":"rs485","parity":"none","stopBits":"1","bitrate":115200}}]}}}});
            let mut errors = Vec::new();
            let c = inspect(&p, &mut errors);
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(c["sensor"]["model"], id);
            assert_eq!(c["sensor"]["fresh_us"], 1234);
            p["instances"]["bsp-peripherals"]["parameters"]["resources"][0]["pins"]["TX"] =
                json!("PD5");
            inspect(&p, &mut errors);
            assert!(!errors.is_empty());
        }
    }
}
