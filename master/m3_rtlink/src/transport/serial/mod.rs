#[cfg(test)]
mod tests;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SerialParity {
    #[default]
    None,
    Odd,
    Even,
}

impl SerialParity {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "odd" | "o" => Self::Odd,
            "even" | "e" => Self::Even,
            _ => Self::None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Odd => "odd",
            Self::Even => "even",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SerialStopBits {
    #[default]
    One,
    Two,
}

impl SerialStopBits {
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "2" | "two" | "Two" => Self::Two,
            _ => Self::One,
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            Self::One => 1,
            Self::Two => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerialConfig {
    pub baud_rate: u32,
    pub data_bits: u8,
    pub parity: SerialParity,
    pub stop_bits: SerialStopBits,
}

impl Default for SerialConfig {
    fn default() -> Self {
        Self {
            baud_rate: 256_000,
            data_bits: 8,
            parity: SerialParity::None,
            stop_bits: SerialStopBits::One,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SerialPortInfo {
    pub port: String,
    pub label: String,
    pub note: String,
}

impl SerialPortInfo {
    pub fn to_option_json(&self) -> Value {
        json!({
            "value": self.port,
            "label": self.label,
            "note": self.note,
            "hideNoteInTrigger": true
        })
    }
}

pub trait SerialStream: Send {
    fn write_all(&mut self, data: &[u8]) -> Result<(), String>;
    fn read_available(&mut self, buf: &mut [u8]) -> Result<usize, String>;
    fn clear_buffers(&mut self) -> Result<(), String>;
}

pub struct SerialPort {
    #[cfg(windows)]
    inner: windows::WinSerialPort,
    #[cfg(unix)]
    inner: unix::UnixSerialPort,
    port_name: String,
    config: SerialConfig,
}

impl SerialPort {
    pub fn open(port: &str, config: SerialConfig) -> Result<Self, String> {
        let trimmed = port.trim();
        if trimmed.is_empty() {
            return Err("未指定串口名称".into());
        }
        #[cfg(windows)]
        let inner = windows::WinSerialPort::open(trimmed, config)?;
        #[cfg(unix)]
        let inner = unix::UnixSerialPort::open(trimmed, config)?;
        Ok(Self {
            inner,
            port_name: trimmed.to_owned(),
            config,
        })
    }

    pub fn port_name(&self) -> &str {
        &self.port_name
    }

    pub fn config(&self) -> SerialConfig {
        self.config
    }
}

impl SerialStream for SerialPort {
    fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        self.inner.write_all(data)
    }

    fn read_available(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        self.inner.read_available(buf)
    }

    fn clear_buffers(&mut self) -> Result<(), String> {
        self.inner.clear_buffers()
    }
}

pub fn list_ports() -> Vec<SerialPortInfo> {
    #[cfg(windows)]
    {
        windows::list_ports()
    }
    #[cfg(unix)]
    {
        unix::list_ports()
    }
    #[cfg(not(any(windows, unix)))]
    {
        Vec::new()
    }
}

pub fn capability() -> crate::transport::AdapterCapability {
    crate::transport::AdapterCapability {
        kind: crate::transport::TransportKind::Serial,
        name: "serial",
        available: cfg!(any(windows, unix)),
        reason: if cfg!(any(windows, unix)) {
            ""
        } else {
            "unsupported platform for serial transport"
        },
    }
}

#[derive(Default)]
pub struct MemorySerialStream {
    pub rx_queue: VecDeque<u8>,
    pub tx_log: Vec<Vec<u8>>,
    pub fail_read: Option<String>,
    pub fail_write: Option<String>,
}

impl MemorySerialStream {
    pub fn push_rx(&mut self, data: &[u8]) {
        self.rx_queue.extend(data.iter().copied());
    }
}

impl SerialStream for MemorySerialStream {
    fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        if let Some(err) = &self.fail_write {
            return Err(err.clone());
        }
        self.tx_log.push(data.to_vec());
        Ok(())
    }

    fn read_available(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        if let Some(err) = &self.fail_read {
            return Err(err.clone());
        }
        let n = buf.len().min(self.rx_queue.len());
        for slot in buf.iter_mut().take(n) {
            *slot = self.rx_queue.pop_front().unwrap();
        }
        Ok(n)
    }

    fn clear_buffers(&mut self) -> Result<(), String> {
        self.rx_queue.clear();
        Ok(())
    }
}
