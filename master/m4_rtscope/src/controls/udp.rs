use serde_json::{Value, json};
use std::net::UdpSocket;

fn payload(key: &str, value: &Value) -> Result<String, String> {
    if key.is_empty() {
        return Err(crate::tr("Missing UDP channel name", "缺少 UDP 通道名称").into());
    }
    let scalar = match value {
        Value::Bool(b) => json!(u8::from(*b)),
        Value::String(s) => match rt_shared::strip_number_separators(s).parse::<f64>() {
            Ok(n) if n.is_finite() => json!(n),
            Ok(_) => {
                return Err(
                    crate::tr("UDP numeric value must be finite", "UDP 数值必须有限").into(),
                );
            }
            Err(_) => json!(s.trim()),
        },
        _ => value.clone(),
    };
    Ok(format!("{}\n", json!({(key):scalar})))
}

pub(super) fn send(target: &str, key: &str, value: &Value) -> Result<(), String> {
    let data = payload(key, value)?;
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    socket.send_to(data.as_bytes(), target).map_err(|e| {
        crate::tr_format!(
            "Failed to send UDP packet to {target}: {e}",
            "向 UDP {target} 发送失败: {e}"
        )
    })?;
    Ok(())
}

#[test]
fn udp_keys_and_numbers_are_preserved() {
    assert_eq!(payload("rate", &json!("1.5")).unwrap(), "{\"rate\":1.5}\n");
    assert!(payload("", &json!(true)).is_err());
    assert!(payload("rate", &json!("NaN")).is_err());
}
