use super::*;

pub(super) fn build_diagnostics_descriptor(project: &Value, parameters_addr: &str) -> Value {
    let hw_periph = &project["instances"]["hw-peripherals"]["parameters"];
    let board_periph = &project["board"]["peripheralSettings"];
    let pwm_hz = board_periph["pwmHz"]
        .as_f64()
        .or_else(|| hw_periph["pwmHz"].as_f64())
        .or_else(|| project["board"]["power"]["pwmHz"].as_f64())
        .unwrap_or(20000.0)
        .max(100.0);
    let divider = board_periph["currentLoopDivider"]
        .as_f64()
        .or_else(|| hw_periph["currentLoopDivider"].as_f64())
        .unwrap_or(1.0)
        .max(1.0);
    let foc_hz = (pwm_hz / divider).round().max(100.0) as u32;
    let period_us = 1_000_000.0 / f64::from(foc_hz);
    let budget_us = (period_us * 0.80 * 100.0).round() / 100.0;

    let hw_drv = &project["instances"]["hw-drivers"]["parameters"];
    let enc_v3 = &project["actuator"]["sensors"]["motorEncoder"];
    let out_enc_v3 = &project["actuator"]["sensors"]["outputEncoder"];
    let motor_enc_present = enc_v3["encoderCapability"]
        .as_str()
        .or_else(|| hw_drv["encoderCapability"].as_str())
        == Some("present");
    let output_enc_present = out_enc_v3["outputEncoderCapability"]
        .as_str()
        .or_else(|| hw_drv["outputEncoderCapability"].as_str())
        == Some("present");
    let enc_present = motor_enc_present || output_enc_present;
    let enc_vendor = if motor_enc_present {
        enc_v3["motorEncoderVendor"]
            .as_str()
            .or_else(|| hw_drv["motorEncoderVendor"].as_str())
            .unwrap_or("")
    } else {
        out_enc_v3["outputEncoderVendor"]
            .as_str()
            .or_else(|| hw_drv["outputEncoderVendor"].as_str())
            .unwrap_or("")
    };
    let enc_model_str = if motor_enc_present {
        enc_v3["motorEncoderModel"]
            .as_str()
            .or_else(|| hw_drv["motorEncoderModel"].as_str())
            .unwrap_or("")
    } else {
        out_enc_v3["outputEncoderModel"]
            .as_str()
            .or_else(|| hw_drv["outputEncoderModel"].as_str())
            .unwrap_or("")
    };
    let (enc_name, enc_model_id) =
        if enc_vendor.eq_ignore_ascii_case("gongwang") || enc_model_str.contains("GW") {
            ("弓望编码器", 1u8)
        } else if enc_vendor.eq_ignore_ascii_case("jingang") || enc_model_str.contains("JG") {
            ("金刚编码器", 2u8)
        } else {
            ("编码器", 0u8)
        };
    let enc_hz = enc_v3["motorEncoderRateHz"]
        .as_u64()
        .or_else(|| hw_drv["motorEncoderRateHz"].as_u64())
        .or_else(|| out_enc_v3["outputEncoderRateHz"].as_u64())
        .or_else(|| hw_drv["outputEncoderRateHz"].as_u64())
        .unwrap_or(u64::from(foc_hz));

    let trq_v3 = &project["actuator"]["sensors"]["torqueSensor"];
    let trq_present = trq_v3["torqueCapability"]
        .as_str()
        .or_else(|| hw_drv["torqueCapability"].as_str())
        == Some("present");
    let trq_vendor = trq_v3["torqueVendor"]
        .as_str()
        .or_else(|| hw_drv["torqueVendor"].as_str())
        .unwrap_or("");
    let trq_model_str = trq_v3["torqueSensorModel"]
        .as_str()
        .or_else(|| hw_drv["torqueSensorModel"].as_str())
        .unwrap_or("");
    let (trq_name, trq_model_id) = if trq_vendor.eq_ignore_ascii_case("kunwei")
        || trq_model_str.to_ascii_uppercase().contains("KW")
    {
        ("坤维力矩传感器", 2u8)
    } else if trq_vendor.eq_ignore_ascii_case("xinjingcheng")
        || trq_model_str.to_ascii_uppercase().contains("XJC")
    {
        ("鑫精诚力矩传感器", 3u8)
    } else if trq_vendor.eq_ignore_ascii_case("sanmuhe")
        || trq_vendor.eq_ignore_ascii_case("songminghe")
        || trq_model_str.to_ascii_uppercase().contains("SMH")
    {
        ("三木禾力矩传感器", 4u8)
    } else {
        ("蓝点力矩传感器", 1u8)
    };
    let trq_hz = trq_v3["torqueRateHz"]
        .as_u64()
        .or_else(|| hw_drv["torqueRateHz"].as_u64())
        .unwrap_or(1000);

    let faults: Vec<Value> = crate::firmware::policy::firmware_policy::FAULTS
        .iter()
        .map(|(bit, id, title)| {
            json!({
                "bit": *bit,
                "id": *id,
                "title": *title,
                "category": crate::firmware::policy::firmware_policy::fault_category(id)
            })
        })
        .collect();

    let alert_codes = json!({
        "1": "无感启动超时: 观测器未达到切换条件",
        "3": "无感观测器失锁: 角度或速度反馈无效",
        "4": "无感参数或采样周期无效",
        "11": "高频注入定位超时: 未取得稳定的转子位置信号",
        "12": "高频注入极性检测失败: 正反向响应差异不足",
        "13": "高频注入失锁: 定位信号过弱或相位波动过大"
    });

    let mut drivers = Vec::new();
    if enc_present {
        drivers.push(json!({
            "slot": 0,
            "id": "encoder",
            "name": enc_name,
            "model": enc_model_id,
            "present": true,
            "reportHz": enc_hz,
            "models": {
                "1": "弓望编码器",
                "2": "金刚编码器"
            },
            "statusBits": {
                "1": [
                    { "mask": 1, "text": "电机超速", "faultMask": 1u32 << 21 },
                    { "mask": 4, "text": "电机端气隙异常(过近或过远)", "faultMask": 1u32 << 22 },
                    { "mask": 16, "text": "编码器过温(超过 125 °C)", "faultMask": 1u32 << 23 }
                ]
            }
        }));
    }
    if trq_present {
        drivers.push(json!({
            "slot": 1,
            "id": "torque_sensor",
            "name": trq_name,
            "model": trq_model_id,
            "present": true,
            "reportHz": trq_hz,
            "defaultFaultMask": (1u32 << 26) | (1u32 << 27),
            "models": {
                "1": "蓝点力矩传感器",
                "2": "坤维力矩传感器",
                "3": "鑫精诚力矩传感器",
                "4": "三木禾力矩传感器"
            },
            "statusBits": {
                "2": [
                    { "mask": 2, "text": "传感器过热" },
                    { "mask": 4, "text": "传感器内部 CRC 校验错误" },
                    { "mask": 8, "text": "VIN 与 GND 短路" },
                    { "mask": 16, "text": "VIN 开路或与 VREF 短路" },
                    { "mask": 32, "text": "VIP 与 GND 短路" },
                    { "mask": 64, "text": "VIP 开路或与 VREF 短路" },
                    { "mask": 128, "text": "传感器内部通信中断" }
                ]
            }
        }));
    }

    json!({
        "modalTitle": "状态",
        "polePairs": crate::model::active_equipment(project, "actuators")["motor"]["polePairs"],
        "note": "",
        "parametersAddress": parameters_addr,
        "ethercatPdoStart": "0x2080",
        "timing": {
            "title": "FOC 状态",
            "frequencyHz": foc_hz,
            "periodUs": (period_us * 100.0).round() / 100.0,
            "budgetUs": budget_us
        },
        "alertCodes": alert_codes,
        "drivers": drivers,
        "faults": faults
    })
}
