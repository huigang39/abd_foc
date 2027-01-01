mod rtlink;

use serde_json::{Value, json};
use std::net::UdpSocket;

mod udp {
    use super::*;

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
}

#[derive(Default)]
pub(crate) struct ControlLink {
    pub profile: Option<String>,
    pub elf: Option<String>,
    pub device: Option<String>,
    pub probe: Option<String>,
    pub speed_khz: Option<u32>,
    pub transport: Option<String>,
    pub interface: Option<String>,
    pub slave: Option<u16>,
    pub udp_tx: Option<String>,
}

impl ControlLink {
    pub fn write(&self, key: &str, value: &Value) -> Result<(), String> {
        let key = key.trim();
        if key.is_empty() || !(value.is_number() || value.is_boolean() || value.is_string()) {
            return Err(crate::tr(
                "A valid control key and scalar value are required",
                "需要有效的控件名称和标量值",
            )
            .into());
        }
        if let Some(name) = key.strip_prefix("udp:") {
            let target = self.udp_tx.as_deref().ok_or_else(|| {
                crate::tr(
                    "Using udp: controls requires --udp-tx <host:port>",
                    "使用 udp: 通道需要指定 --udp-tx <host:port>",
                )
            })?;
            return udp::send(target, name.trim(), value);
        }
        if let Some(addr) = key.strip_prefix("mem:") {
            return self.write_memory(addr, value);
        }
        if self.has_profile()
            || self.elf.is_some()
            || key.starts_with("0x")
            || key.starts_with("0X")
            || key.starts_with("sdo:")
        {
            return self.write_parameter(key, value);
        }
        if let Some(target) = &self.udp_tx {
            return udp::send(target, key, value);
        }
        Err(crate::tr_format!(
            "Cannot write \"{key}\"; specify --elf, --profile, --udp-tx, or a direct address",
            "无法写入 \"{key}\", 请指定 --elf, --profile, --udp-tx 或直接地址"
        ))
    }
}
