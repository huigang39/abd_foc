use std::time::{Duration, Instant};

pub struct FrameClock {
    previous: Option<u32>,
    elapsed_us: u64,
    origin: Instant,
    period_us: u32,
    pub frames: u64,
    pub long_intervals: u64,
    pub max_interval_us: u32,
}

impl FrameClock {
    pub fn new(period_us: u32, origin: Instant) -> Self {
        Self {
            previous: None,
            elapsed_us: 0,
            origin,
            period_us,
            frames: 0,
            long_intervals: 0,
            max_interval_us: 0,
        }
    }

    pub fn advance(&mut self, timestamp: u32) -> Result<Instant, String> {
        if let Some(previous) = self.previous {
            let delta = timestamp.wrapping_sub(previous);
            if delta == 0 || delta >= 0x8000_0000 {
                return Err("HSS 时间戳重复或倒退, 已停止本次高速采集".into());
            }
            self.elapsed_us += u64::from(delta);
            self.max_interval_us = self.max_interval_us.max(delta);
            self.long_intervals += u64::from(u64::from(delta) * 2 > u64::from(self.period_us) * 3);
        }
        self.previous = Some(timestamp);
        self.frames += 1;
        Ok(self.origin + Duration::from_micros(self.elapsed_us))
    }

    pub fn actual_hz(&self) -> f64 {
        if self.elapsed_us == 0 {
            0.0
        } else {
            self.frames.saturating_sub(1) as f64 * 1_000_000.0 / self.elapsed_us as f64
        }
    }

    pub fn origin(&self) -> Instant {
        self.origin
    }
}

pub struct Stream {
    bytes: Vec<u8>,
    carry: usize,
    frame_size: usize,
    request_size: usize,
    pub clock: FrameClock,
    pub received_bytes: u64,
}

impl Stream {
    pub fn new(payload_size: usize, period_us: u32, origin: Instant) -> Result<Self, String> {
        if !(1..=4096).contains(&payload_size) || !(20..=100_000).contains(&period_us) {
            return Err("HSS 帧大小或周期无效".into());
        }
        Ok(Self {
            bytes: vec![0; 65_536],
            carry: 0,
            frame_size: 4 + payload_size,
            request_size: 4096,
            clock: FrameClock::new(period_us, origin),
            received_bytes: 0,
        })
    }

    pub fn reset_clock(&mut self, origin: Instant) {
        self.clock = FrameClock::new(self.clock.period_us, origin);
    }

    pub fn read(
        &mut self,
        mut read: impl FnMut(&mut [u8]) -> Result<usize, String>,
        mut frame: impl FnMut(Instant, &[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        let capacity = (self.request_size / self.frame_size).max(1) * self.frame_size;
        let request = capacity - self.carry;
        let count = read(&mut self.bytes[self.carry..capacity])?;
        if count > request {
            return Err("HSS 返回的数据长度超过读取缓冲区".into());
        }
        self.received_bytes += count as u64;
        let total = self.carry + count;
        let consumed = total / self.frame_size * self.frame_size;
        for bytes in self.bytes[..consumed].chunks_exact(self.frame_size) {
            let timestamp = u32::from_le_bytes(bytes[..4].try_into().unwrap());
            let at = self.clock.advance(timestamp)?;
            frame(at, &bytes[4..])?;
        }
        self.bytes.copy_within(consumed..total, 0);
        self.carry = total - consumed;
        let full = count == request;
        self.request_size = if full {
            (self.request_size * 2).min(self.bytes.len())
        } else {
            (self.request_size / 2).max(4096)
        };
        Ok(full)
    }
}
