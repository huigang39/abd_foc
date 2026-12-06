use super::{DataType, Layout};
use rtcore::{MemoryVariable, VariableReading};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub const MAX_VARIABLES: usize = 16;
const REQUEST_BYTES: usize = 176;
const SAMPLE_BYTES: usize = 148;

fn next_revision() -> u32 {
    use std::sync::{
        LazyLock,
        atomic::{AtomicU32, Ordering},
    };
    static NEXT: LazyLock<AtomicU32> = LazyLock::new(|| {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u32
            ^ std::process::id().rotate_left(17);
        AtomicU32::new(seed)
    });
    NEXT.fetch_add(1, Ordering::Relaxed).wrapping_add(1).max(1)
}

#[derive(Default)]
pub(super) struct Monitor {
    variables: Vec<Arc<MemoryVariable>>,
    revision: u32,
    output: Option<usize>,
    input: Option<usize>,
    period_us: u32,
    sequence: Option<u32>,
    updated: Option<Instant>,
    pub status: &'static str,
    pub timestamp_us: Option<u32>,
}

fn range(layout: &Layout, indices: impl Iterator<Item = u16>) -> Option<usize> {
    let mut start = None;
    for (i, index) in indices.enumerate() {
        let entry = layout
            .entries
            .iter()
            .find(|entry| entry.index == index && entry.subindex == 0)?;
        if entry.bit_length != 32
            || entry.data_type != DataType::Unsigned
            || entry.bit_offset % 8 != 0
        {
            return None;
        }
        let first = *start.get_or_insert(entry.bit_offset / 8);
        if entry.bit_offset / 8 != first + i * 4 || first + (i + 1) * 4 > layout.bytes() {
            return None;
        }
    }
    start
}

pub fn supported(rx: &Layout, tx: &Layout) -> bool {
    range(rx, (0x2500..0x250c).chain(0x2510..0x2530)).is_some()
        && range(tx, (0x2600..0x2605).chain(0x2610..0x2630)).is_some()
}

pub fn validate(variables: &[Arc<MemoryVariable>]) -> Result<(), String> {
    if variables.len() > MAX_VARIABLES {
        return Err(format!("EtherCAT 最多同时监视 {MAX_VARIABLES} 个变量。"));
    }
    for variable in variables {
        let image = variable
            .image
            .as_ref()
            .ok_or("ELF 缺少匹配的构建清单，请选择构建目录内的 ELF 文件。")?;
        if image.core > 1
            || !variable.little_endian
            || variable
                .address
                .checked_add(variable.scalar.size() as u32)
                .is_none()
        {
            return Err("此变量的地址或目标核心不受支持。".into());
        }
        if variable.image != variables[0].image {
            return Err("同一组监视变量须来自同一版本、同一核心的固件。".into());
        }
    }
    Ok(())
}

impl Monitor {
    pub fn configure(&mut self, variables: Vec<Arc<MemoryVariable>>) -> Result<(), String> {
        validate(&variables)?;
        self.variables = variables;
        self.revision = next_revision();
        self.sequence = None;
        self.updated = None;
        self.timestamp_us = None;
        Ok(())
    }
    pub fn bind(&mut self, rx: &Layout, tx: &Layout, period_us: u32) {
        self.output = range(rx, (0x2500..0x250c).chain(0x2510..0x2530));
        self.input = range(tx, (0x2600..0x2605).chain(0x2610..0x2630));
        self.period_us = period_us.clamp(100, 1_000_000);
        self.revision = next_revision();
        self.sequence = None;
        self.updated = None;
        self.timestamp_us = None;
    }
    pub fn write(&mut self, outputs: &mut [u8]) {
        let Some(at) = self.output.filter(|_| self.input.is_some()) else {
            self.status = "固件不支持变量监视";
            return;
        };
        let Some(bytes) = outputs.get_mut(at..at + REQUEST_BYTES) else {
            return;
        };
        bytes.fill(0);
        let Some(first) = self.variables.first() else {
            self.status = "";
            return;
        };
        let image = first.image.as_ref().unwrap();
        bytes[0..4].copy_from_slice(&self.revision.to_le_bytes());
        bytes[4..8].copy_from_slice(&image.core.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.period_us.to_le_bytes());
        bytes[12..16].copy_from_slice(&(self.variables.len() as u32).to_le_bytes());
        bytes[16..48].copy_from_slice(&image.build);
        for (slot, variable) in self.variables.iter().enumerate() {
            let at = 48 + slot * 8;
            bytes[at..at + 4].copy_from_slice(&variable.address.to_le_bytes());
            bytes[at + 4..at + 8].copy_from_slice(&(variable.scalar.size() as u32).to_le_bytes());
        }
        self.status = "等待映射确认";
    }
    pub fn read(&mut self, inputs: &[u8], now: Instant) -> Arc<[VariableReading]> {
        if self.variables.is_empty() {
            return Arc::from([]);
        }
        let bytes = self.input.and_then(|at| inputs.get(at..at + SAMPLE_BYTES));
        let mut valid = 0;
        if let Some(bytes) = bytes {
            let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            if word(0) == self.revision {
                let sequence = word(4);
                if self.sequence != Some(sequence) {
                    self.sequence = Some(sequence);
                    self.updated = Some(now);
                }
                self.timestamp_us = Some(word(8));
                self.status = match word(16) {
                    0 => "采集中",
                    1 => "ELF 与设备固件版本不匹配",
                    2 => "监视配置无效",
                    3 => "监视请求已超时",
                    4 => "部分变量地址不可读取",
                    _ => "等待目标核心采样",
                };
                let stale = self.updated.is_none_or(|at| {
                    now.saturating_duration_since(at)
                        > Duration::from_micros((u64::from(self.period_us) * 4).max(100_000))
                });
                if stale {
                    self.status = "变量采样已停止";
                }
                if !stale && matches!(word(16), 0 | 4) {
                    valid = word(12);
                }
            } else {
                self.status = "等待映射确认";
                self.timestamp_us = None;
            }
        }
        self.variables
            .iter()
            .enumerate()
            .map(|(slot, variable)| {
                let value = if valid & (1 << slot) != 0 {
                    let at = 20 + slot * 8;
                    bytes
                        .and_then(|bytes| variable.scalar.decode(&bytes[at..at + 8], true))
                        .unwrap_or(f64::NAN)
                } else {
                    f64::NAN
                };
                VariableReading {
                    variable: variable.clone(),
                    value,
                }
            })
            .collect::<Vec<_>>()
            .into()
    }
}


