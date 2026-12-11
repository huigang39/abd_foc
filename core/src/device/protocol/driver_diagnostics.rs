use std::time::Instant;

pub fn format_count(value: u32) -> String {
    if value < 1000 {
        return value.to_string();
    }
    for (scale, unit) in [(1_000., "K"), (1_000_000., "M"), (1_000_000_000., "G")] {
        let scaled = (f64::from(value) / scale * 100.).round() / 100.;
        if scaled < 1000. {
            let text = format!("{scaled:.2}");
            return format!(
                "{} {unit}",
                text.trim_end_matches('0').trim_end_matches('.')
            );
        }
    }
    value.to_string()
}

pub fn format_interval_us(value: u32) -> String {
    if value < 1000 {
        return format!("{value} μs");
    }
    let (scale, unit) = if value < 1_000_000 {
        (1000., "ms")
    } else {
        (1_000_000., "s")
    };
    let text = format!("{:.3}", f64::from(value) / scale);
    format!(
        "{} {unit}",
        text.trim_end_matches('0').trim_end_matches('.')
    )
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DriverStatistics {
    pub model: u8,
    pub valid_frames: u32,
    pub checksum_failures: u32,
    pub timeout_events: u32,
    pub missing_responses: Option<u32>,
    pub uart_errors: u32,
    pub last_valid_age_us: Option<u32>,
    pub present: bool,
    pub valid: bool,
    pub device_status: u32,
    pub status_supported: bool,
    pub status_received: bool,
    pub estimated_loss: bool,
    pub sample_period_us: u32,
}

impl DriverStatistics {
    pub fn device_fault_mask(&self, slot: usize) -> u32 {
        match (slot, self.model) {
            (0, 1) => [(1, 1 << 21), (4, 1 << 22), (16, 1 << 23)]
                .iter()
                .filter(|(status, _)| self.device_status & status != 0)
                .fold(0, |mask, (_, fault)| mask | fault),
            (1, _) if self.device_status != 0 => (1 << 26) | (1 << 27),
            _ => 0,
        }
    }
    pub fn name(&self, slot: usize) -> &'static str {
        match (slot, self.model) {
            (0, 1) => "弓望编码器",
            (0, 2) => "金刚编码器",
            (0, _) => "编码器",
            (1, 1) => "蓝点力矩传感器",
            (1, 2) => "昆维力矩传感器",
            (1, 3) => "鑫精诚力矩传感器",
            (1, 4) => "松铭禾力矩传感器",
            _ => "力矩传感器",
        }
    }
    pub fn device_messages(&self, slot: usize) -> Option<String> {
        if !self.status_supported {
            return None;
        }
        if !self.status_received {
            return Some(if self.device_status & 0xff00 != 0 {
                "传感器上报异常, 等待详细诊断".into()
            } else {
                "尚未收到器件状态".into()
            });
        }

        let definitions: &[(u32, &str)] = match (slot, self.model) {
            (0, 1) => &[
                (1, "电机超速"),
                (4, "电机端气隙异常(过近或过远)"),
                (16, "编码器过温(超过 125 °C)"),
            ],
            (1, 2) => &[
                (2, "传感器过热"),
                (4, "传感器内部 CRC 校验错误"),
                (8, "VIN 与 GND 短路"),
                (16, "VIN 开路或与 VREF 短路"),
                (32, "VIP 与 GND 短路"),
                (64, "VIP 开路或与 VREF 短路"),
                (128, "传感器内部通信中断"),
            ],
            _ => &[],
        };
        let mut messages: Vec<String> = definitions
            .iter()
            .filter(|(bit, _)| self.device_status & bit != 0)
            .map(|(_, s)| (*s).into())
            .collect();
        let known = definitions.iter().fold(0, |mask, (bit, _)| mask | bit);
        let unknown = (self.device_status & 0xff) & !known;
        for bit in 0..8 {
            if unknown & (1 << bit) != 0 {
                messages.push(format!("未识别的器件状态(位 {bit})"));
            }
        }
        if slot == 1 && self.model == 2 && self.device_status & 0xff00 != 0 && messages.is_empty() {
            messages.push("传感器上报异常, 诊断字未给出具体原因".into());
        }
        Some(if messages.is_empty() {
            "正常".into()
        } else {
            messages.join(";")
        })
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct DriverDiagnostics {
    pub boot: u32,
    pub faults: u32,
    pub warnings: u32,
    pub drivers: [DriverStatistics; 2],
    pub foc_timing: Option<FocTiming>,
    pub sound: Option<SoundDiagnostics>,
    pub sensorless: Option<SensorlessDiagnostics>,
    #[serde(skip)]
    pub updated: Option<Instant>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FocTiming {
    pub latest_us: f64,
    pub window_max_us: f64,
    pub maximum_us: f64,
    pub average_ns: u32,
    pub period_us: u32,
    pub budget_us: f64,
    pub samples: u32,
    pub overruns: u32,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct SoundDiagnostics {
    pub amplitude_a: f32,
    pub available_a: f32,
    pub limit_a: f32,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct SensorlessDiagnostics {
    pub stage: u32,
    pub error: u32,
}

impl SensorlessDiagnostics {
    pub fn error_message(self) -> Option<&'static str> {
        match self.error {
            0 => None,
            1 => Some("无感启动超时: 观测器未达到切换条件"),
            3 => Some("无感观测器失锁: 角度或速度反馈无效"),
            4 => Some("无感参数或采样周期无效"),
            11 => Some("高频注入定位超时: 未取得稳定的转子位置信号"),
            12 => Some("高频注入极性检测失败: 正反向响应差异不足"),
            13 => Some("高频注入失锁: 定位信号过弱或相位波动过大"),
            _ => Some("无感运行异常: 未知诊断码"),
        }
    }
}

impl DriverDiagnostics {
    pub fn decode(boot: u32, bytes: &[u8]) -> Result<Self, String> {
        if !matches!(bytes.len(), 80 | 116 | 132 | 144 | 148) {
            return Err("驱动统计长度不正确".into());
        }
        let word = |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
        if word(0) != 0x31474444 {
            return Err("当前固件未提供驱动通信统计".into());
        }
        let mut drivers = std::array::from_fn(|_| DriverStatistics::default());
        for (i, d) in drivers.iter_mut().enumerate() {
            let base = 4 + i * 8;
            let flags = word(base + 6);
            if flags & !0xff7f != 0 {
                return Err("驱动统计版本不兼容".into());
            }
            *d = DriverStatistics {
                model: (flags >> 8) as u8,
                valid_frames: word(base),
                checksum_failures: word(base + 1),
                timeout_events: word(base + 2),
                missing_responses: (flags & 8 != 0).then(|| word(base + 3)),
                uart_errors: word(base + 4),
                last_valid_age_us: (flags & 4 != 0).then(|| word(base + 5)),
                present: flags & 1 != 0,
                valid: flags & 2 != 0,
                device_status: word(base + 7) & 0xffff,
                status_supported: flags & 16 != 0,
                status_received: flags & 32 != 0,
                estimated_loss: flags & 64 != 0,
                sample_period_us: word(base + 7) >> 16,
            };
        }
        Ok(Self {
            boot,
            faults: word(2),
            warnings: word(3),
            drivers,
            foc_timing: if bytes.len() >= 116 && word(27) > 0 {
                let scale = match word(20) {
                    0x314d4954 => Some(1.),
                    0x324d4954 if bytes.len() >= 148 && word(36) > 0 => {
                        Some(1_000_000. / f64::from(word(36)))
                    }
                    _ => None,
                };
                scale.map(|scale| FocTiming {
                    latest_us: f64::from(word(21)) * scale,
                    window_max_us: f64::from(word(22)) * scale,
                    maximum_us: f64::from(word(23)) * scale,
                    average_ns: if word(20) == 0x314d4954 {
                        word(24)
                    } else {
                        (f64::from(word(24)) * scale * 1000.).round() as u32
                    },
                    period_us: word(25),
                    budget_us: f64::from(word(26)) * scale,
                    samples: word(27),
                    overruns: word(28),
                })
            } else {
                None
            },
            sound: (bytes.len() >= 132 && word(29) == 0x31444e53)
                .then(|| SoundDiagnostics {
                    amplitude_a: f32::from_bits(word(30)),
                    available_a: f32::from_bits(word(31)),
                    limit_a: f32::from_bits(word(32)),
                })
                .filter(|s| {
                    [s.amplitude_a, s.available_a, s.limit_a]
                        .iter()
                        .all(|v| v.is_finite() && *v >= 0.0)
                        && s.limit_a > 0.0
                        && s.amplitude_a <= s.limit_a
                        && s.available_a <= s.limit_a
                }),
            sensorless: (bytes.len() >= 144 && word(33) == 0x31534e53).then(|| {
                SensorlessDiagnostics {
                    stage: word(34),
                    error: word(35),
                }
            }),
            updated: Some(Instant::now()),
            error: None,
        })
    }
    pub fn stale(&self) -> bool {
        self.updated.is_none_or(|t| t.elapsed().as_secs_f32() > 2.0) || self.error.is_some()
    }
}
