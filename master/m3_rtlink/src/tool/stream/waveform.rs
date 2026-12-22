use serde_json::Value;
use std::f64::consts::TAU;

#[derive(Clone, Debug, PartialEq)]
pub enum SignalSource {
    Const(f64),
    Step {
        from: f64,
        to: f64,
        at_s: f64,
    },
    Sine {
        bias: f64,
        amplitude: f64,
        freq_hz: f64,
        phase_rad: f64,
    },
    Square {
        low: f64,
        high: f64,
        freq_hz: f64,
        duty: f64,
    },
    Triangle {
        low: f64,
        high: f64,
        freq_hz: f64,
    },
    Ramp {
        from: f64,
        to: f64,
        duration_s: f64,
    },
    Live {
        initial: f64,
    },
}

fn parse_num(raw: &str, label: &str) -> Result<f64, String> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("无效的{label}数值\"{raw}\""))
}

fn split_args(raw: &str) -> Result<Vec<f64>, String> {
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    raw.split(',')
        .map(|part| parse_num(part, "波形参数"))
        .collect()
}

impl SignalSource {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("发送信号表达式不能为空".into());
        }
        if let Ok(constant) = trimmed.parse::<f64>()
            && constant.is_finite()
        {
            return Ok(Self::Const(constant));
        }
        let (kind_raw, args_raw) = if let Some(open) = trimmed.find('(') {
            let close = trimmed
                .rfind(')')
                .filter(|&c| c > open)
                .ok_or_else(|| format!("信号表达式\"{trimmed}\"缺少右括号 ')'"))?;
            (&trimmed[..open], &trimmed[open + 1..close])
        } else if let Some((k, rest)) = trimmed.split_once([':', '=']) {
            (k, rest)
        } else {
            (trimmed, "")
        };
        let kind = kind_raw.trim().to_ascii_lowercase();
        let nums = split_args(args_raw)?;
        match kind.as_str() {
            "const" | "dc" => {
                if nums.len() != 1 {
                    return Err("const 信号格式: const(<val>)".into());
                }
                Ok(Self::Const(nums[0]))
            }
            "live" | "external" => {
                let initial = nums.first().copied().unwrap_or(0.0);
                Ok(Self::Live { initial })
            }
            "step" => {
                if nums.len() != 3 {
                    return Err("step 信号格式: step(<from>,<to>,<at_ms>)".into());
                }
                Ok(Self::Step {
                    from: nums[0],
                    to: nums[1],
                    at_s: (nums[2].max(0.0)) * 1e-3,
                })
            }
            "sine" | "sin" => {
                if !(3..=4).contains(&nums.len()) {
                    return Err("sine 信号格式: sine(<bias>,<amp>,<freq_hz>[,<phase_deg>])".into());
                }
                let phase_deg = nums.get(3).copied().unwrap_or(0.0);
                Ok(Self::Sine {
                    bias: nums[0],
                    amplitude: nums[1],
                    freq_hz: nums[2].max(0.0),
                    phase_rad: phase_deg.to_radians(),
                })
            }
            "square" | "rect" => {
                if !(3..=4).contains(&nums.len()) {
                    return Err("square 信号格式: square(<low>,<high>,<freq_hz>[,<duty>])".into());
                }
                let duty = nums.get(3).copied().unwrap_or(0.5).clamp(0.0, 1.0);
                Ok(Self::Square {
                    low: nums[0],
                    high: nums[1],
                    freq_hz: nums[2].max(0.0),
                    duty,
                })
            }
            "triangle" | "tri" => {
                if nums.len() != 3 {
                    return Err("triangle 信号格式: triangle(<low>,<high>,<freq_hz>)".into());
                }
                Ok(Self::Triangle {
                    low: nums[0],
                    high: nums[1],
                    freq_hz: nums[2].max(0.0),
                })
            }
            "ramp" => {
                if nums.len() != 3 {
                    return Err("ramp 信号格式: ramp(<from>,<to>,<duration_ms>)".into());
                }
                Ok(Self::Ramp {
                    from: nums[0],
                    to: nums[1],
                    duration_s: (nums[2].max(1e-3)) * 1e-3,
                })
            }
            other => Err(format!(
                "未知发送信号类型\"{other}\". 可选: const, step, sine, square, triangle, ramp, live"
            )),
        }
    }

    pub fn from_json(value: &Value) -> Result<Self, String> {
        if let Some(num) = value.as_f64().filter(|v| v.is_finite()) {
            return Ok(Self::Const(num));
        }
        if let Some(text) = value.as_str() {
            return Self::parse(text);
        }
        let kind = value
            .get("kind")
            .or_else(|| value.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("const")
            .to_ascii_lowercase();
        let f = |key: &str, default: f64| -> f64 {
            value.get(key).and_then(Value::as_f64).unwrap_or(default)
        };
        match kind.as_str() {
            "const" | "dc" => Ok(Self::Const(f("value", 0.0))),
            "live" | "external" => Ok(Self::Live {
                initial: f("initial", f("value", 0.0)),
            }),
            "step" => Ok(Self::Step {
                from: f("from", 0.0),
                to: f("to", 1.0),
                at_s: f("atMs", 500.0).max(0.0) * 1e-3,
            }),
            "sine" | "sin" => Ok(Self::Sine {
                bias: f("bias", 0.0),
                amplitude: f("amplitude", 1.0),
                freq_hz: f("freqHz", 1.0).max(0.0),
                phase_rad: f("phaseDeg", 0.0).to_radians(),
            }),
            "square" | "rect" => Ok(Self::Square {
                low: f("low", 0.0),
                high: f("high", 1.0),
                freq_hz: f("freqHz", 1.0).max(0.0),
                duty: f("duty", 0.5).clamp(0.0, 1.0),
            }),
            "triangle" | "tri" => Ok(Self::Triangle {
                low: f("low", 0.0),
                high: f("high", 1.0),
                freq_hz: f("freqHz", 1.0).max(0.0),
            }),
            "ramp" => Ok(Self::Ramp {
                from: f("from", 0.0),
                to: f("to", 1.0),
                duration_s: f("durationMs", 1000.0).max(1e-3) * 1e-3,
            }),
            other => Err(format!("未知 JSON 信号类型\"{other}\"")),
        }
    }

    pub fn eval(&self, t_s: f64, live_override: Option<f64>) -> f64 {
        if let Some(v) = live_override.filter(|v| v.is_finite()) {
            return v;
        }
        let t = t_s.max(0.0);
        match *self {
            Self::Const(v) => v,
            Self::Live { initial } => initial,
            Self::Step { from, to, at_s } => {
                if t >= at_s {
                    to
                } else {
                    from
                }
            }
            Self::Sine {
                bias,
                amplitude,
                freq_hz,
                phase_rad,
            } => bias + amplitude * (TAU * freq_hz * t + phase_rad).sin(),
            Self::Square {
                low,
                high,
                freq_hz,
                duty,
            } => {
                if freq_hz <= 0.0 {
                    low
                } else {
                    let phase = (t * freq_hz).fract();
                    if phase < duty { high } else { low }
                }
            }
            Self::Triangle { low, high, freq_hz } => {
                if freq_hz <= 0.0 {
                    low
                } else {
                    let phase = (t * freq_hz).fract();
                    let tri = if phase < 0.5 {
                        phase * 2.0
                    } else {
                        2.0 - phase * 2.0
                    };
                    low + (high - low) * tri
                }
            }
            Self::Ramp {
                from,
                to,
                duration_s,
            } => {
                let ratio = (t / duration_s.max(1e-9)).clamp(0.0, 1.0);
                from + (to - from) * ratio
            }
        }
    }

    pub fn summary(&self) -> String {
        match *self {
            Self::Const(v) => format!("const({v})"),
            Self::Live { initial } => format!("live({initial})"),
            Self::Step { from, to, at_s } => format!("step({from}->{to} @ {:.1}ms)", at_s * 1e3),
            Self::Sine {
                bias,
                amplitude,
                freq_hz,
                ..
            } => format!("sine({bias}+-{amplitude} @ {freq_hz}Hz)"),
            Self::Square {
                low,
                high,
                freq_hz,
                duty,
            } => format!("square({low}..{high} @ {freq_hz}Hz, duty={duty})"),
            Self::Triangle { low, high, freq_hz } => {
                format!("triangle({low}..{high} @ {freq_hz}Hz)")
            }
            Self::Ramp {
                from,
                to,
                duration_s,
            } => format!("ramp({from}->{to} / {:.1}ms)", duration_s * 1e3),
        }
    }
}
