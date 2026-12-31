use crate::generator::{array, issue, text};
use serde_json::{Value, json};

pub fn inspect(project: &Value, issues: &mut Vec<Value>) -> Value {
    let sensors = &project["instances"]["hw-drivers"]["parameters"];
    if sensors["torqueCapability"] != "present" {
        return json!({"enabled":false});
    }
    let mut add = |key: &str, message: &str| {
        issues.push(issue(
            "torque-binding",
            message,
            &format!("hw-drivers.{key}"),
        ))
    };
    let key = text(&sensors["torqueSensorModel"]);
    let model = rt_shared::model::status::torque_sensor_id(key)
        .or_else(|| {
            crate::config::catalog::external_device("torque", key)
                .and_then(|d| d["wireId"].as_u64())
                .map(|id| id as u8)
        })
        .unwrap_or_else(|| {
            add("torqueSensorModel", "力矩传感器型号缺少协议实现");
            0
        });
    let resources = array(&project["instances"]["hw-peripherals"]["parameters"]["resources"]);
    let resource = resources
        .iter()
        .find(|r| r["id"] == sensors["torqueSensorResource"]);
    let Some(resource) = resource else {
        add("torqueSensorResource", "请选择力矩传感器的独立 UART 外设");
        return json!({"enabled":false});
    };
    let generic = crate::platforms::for_project(project)
        .is_some_and(|p| p.backend == crate::platforms::Backend::Generic);
    let inst_name = text(&resource["instance"]);
    if (!generic && !matches!(inst_name, "USART2" | "USART3"))
        || resource["kind"] != "uart"
        || sensors["torqueSensorInterface"] != "rs485"
        || resource["settings"]["physical"] != "rs485"
        || resource["settings"]["parity"] != "none"
        || resource["settings"]["stopBits"] != "1"
    {
        add(
            "torqueSensorResource",
            if generic {
                "力矩传感器需要 RS-485 UART, 8N1"
            } else {
                "当前力矩板级适配支持 USART2 或 USART3, RS-485, 8N1"
            },
        );
    }
    let pins = &resource["pins"];
    let tx = if generic {
        crate::generator::generic_board::pin(project, text(&pins["TX"])).unwrap_or_else(|| {
            add("torqueSensorResource", "力矩传感器引脚缺少平台编号映射");
            (0, 0)
        })
    } else {
        match (inst_name, text(&pins["TX"])) {
            ("USART2", "PA2") => (1, 2),
            ("USART2", "PD5") => (4, 5),
            ("USART3", "PB10") => (2, 10),
            ("USART3", "PC10") => (3, 10),
            ("USART3", "PD8") => (4, 8),
            _ => {
                add("torqueSensorResource", "力矩传感器 UART TX 引脚不匹配");
                (0, 0)
            }
        }
    };
    let rx = if generic {
        crate::generator::generic_board::pin(project, text(&pins["RX"])).unwrap_or_else(|| {
            add("torqueSensorResource", "力矩传感器引脚缺少平台编号映射");
            (0, 0)
        })
    } else {
        match (inst_name, text(&pins["RX"])) {
            ("USART2", "PA3") => (1, 3),
            ("USART2", "PD6") => (4, 6),
            ("USART3", "PB11") => (2, 11),
            ("USART3", "PC11") => (3, 11),
            ("USART3", "PD9") => (4, 9),
            _ => {
                add("torqueSensorResource", "力矩传感器 UART RX 引脚不匹配");
                (0, 0)
            }
        }
    };
    let de = if generic {
        crate::generator::generic_board::pin(project, text(&pins["DE"])).unwrap_or_else(|| {
            add("torqueSensorResource", "力矩传感器引脚缺少平台编号映射");
            (0, 0)
        })
    } else {
        match (inst_name, text(&pins["DE"])) {
            ("USART2", "PA1") => (1, 1),
            ("USART2", "PD4") => (4, 4),
            ("USART3", "PB14") => (2, 14),
            ("USART3", "PD12") => (4, 12),
            _ => {
                add("torqueSensorResource", "力矩传感器 RS-485 DE 引脚不匹配");
                (0, 0)
            }
        }
    };
    for other in resources.iter().filter(|r| r["id"] != resource["id"]) {
        if other["instance"] == resource["instance"]
            || other["pins"].as_object().is_some_and(|p| {
                p.values()
                    .any(|v| v == &pins["TX"] || v == &pins["RX"] || v == &pins["DE"])
            })
        {
            add("torqueSensorResource", "力矩传感器外设或引脚与其他外设冲突");
        }
    }
    let baud = resource["settings"]["bitrate"].as_u64().unwrap_or(0);
    let divider = (100_000_000 + baud / 2).checked_div(baud).unwrap_or(0);
    if (!generic
        && (!(16..=65535).contains(&divider)
            || baud > 6_250_000
            || (100_000_000u64.abs_diff(baud.saturating_mul(divider)) as u128) * 100
                > (baud as u128) * (divider as u128)))
        || baud == 0
        || sensors["torqueSensorBitrate"].as_u64() != Some(baud)
    {
        add(
            "torqueSensorBitrate",
            if generic {
                "力矩波特率须为正数并与外设一致"
            } else {
                "力矩波特率须与外设一致, USART3 分频误差不得超过 1%"
            },
        );
    }
    let fresh = crate::fault_timing::resolve(
        project,
        "torque_timeout",
        "timeoutMs",
        crate::torque_sensor::FRESHNESS_US,
    )
    .unwrap_or_else(|e| {
        add("timeoutMs", &e);
        0
    });
    let checksum = crate::fault_timing::resolve(project, "torque_checksum", "failureDurationMs", 0)
        .unwrap_or_else(|e| {
            add("failureDurationMs", &e);
            0
        });
    if sensors["torqueSensorUnit"] != "nm" {
        add(
            "torqueSensorUnit",
            "内置力矩协议已换算为 N·m, 请选择 N·m 输出单位",
        );
    }

    let instance = if generic {
        crate::generator::generic_board::instance(project, text(&resource["instance"]))
            .unwrap_or_else(|| {
                add("torqueSensorResource", "UART 缺少平台编号映射");
                0
            })
    } else if inst_name == "USART2" {
        2
    } else {
        3
    };
    json!({"enabled":true,"sensor":{"model":model,"startup_delay_us":crate::torque_sensor::STARTUP_DELAY_US,"retry_us":crate::torque_sensor::RETRY_US,"fresh_us":fresh,"checksum_failure_us":checksum},"uart":{"instance":instance,"baud":baud,"tx_port":tx.0,"tx_pin":tx.1,"rx_port":rx.0,"rx_pin":rx.1,"rs485":true,"de_port":de.0,"de_pin":de.1}})
}
