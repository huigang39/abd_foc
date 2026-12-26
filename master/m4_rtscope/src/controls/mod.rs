mod rtlink;
mod udp;

use serde_json::Value;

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
