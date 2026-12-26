use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const MAX_SWEEP_POINTS: usize = 200;
pub const MIN_FREQ_HZ: f64 = 0.05;
pub const MAX_FREQ_HZ: f64 = 2000.0;
pub const MIN_DWELL_S: f64 = 0.1;
pub const MAX_DWELL_S: f64 = 30.0;
pub const MAX_SETTLE_S: f64 = 10.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SysIdPreset {
    PositionClosed,
    #[default]
    #[serde(alias = "plant_velocity", alias = "custom")]
    VelocityClosed,
    TorqueClosed,
    #[serde(alias = "effort_closed", alias = "current_closed")]
    IqClosed,
    IdClosed,
}

impl SysIdPreset {
    pub const ALL: [Self; 5] = [
        Self::PositionClosed,
        Self::VelocityClosed,
        Self::TorqueClosed,
        Self::IqClosed,
        Self::IdClosed,
    ];

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "position_closed" | "position" | "csp" => Self::PositionClosed,
            "velocity_closed" | "velocity" | "csv" => Self::VelocityClosed,
            "torque_closed" | "torque" => Self::TorqueClosed,
            "iq_closed" | "iq" | "current_closed" | "current" | "effort_closed" | "effort"
            | "cst" => Self::IqClosed,
            "id_closed" | "id" => Self::IdClosed,
            _ => Self::VelocityClosed,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PositionClosed => "position_closed",
            Self::VelocityClosed => "velocity_closed",
            Self::TorqueClosed => "torque_closed",
            Self::IqClosed => "iq_closed",
            Self::IdClosed => "id_closed",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::PositionClosed => "位置环",
            Self::VelocityClosed => "速度环",
            Self::TorqueClosed => "力矩环",
            Self::IqClosed => "q 轴电流环",
            Self::IdClosed => "d 轴电流环",
        }
    }

    pub const fn note(self) -> &'static str {
        match self {
            Self::PositionClosed => "CSP · 输出轴位置",
            Self::VelocityClosed => "CSV · 输出轴速度",
            Self::TorqueClosed => "CST (开力矩闭环) · 负载力矩",
            Self::IqClosed => "CST (关力矩闭环) · q 轴电流",
            Self::IdClosed => "CST (关力矩闭环) · d 轴电流",
        }
    }

    pub const fn mode(self) -> i8 {
        match self {
            Self::PositionClosed => 8,
            Self::VelocityClosed => 9,
            Self::TorqueClosed | Self::IqClosed | Self::IdClosed => 10,
        }
    }

    pub const fn output_signal(self) -> &'static str {
        match self {
            Self::PositionClosed => "output_position_rad",
            Self::VelocityClosed => "output_velocity_rad_s",
            Self::TorqueClosed => "load_torque_nm",
            Self::IqClosed => "iq_a",
            Self::IdClosed => "id_a",
        }
    }

    pub const fn native_unit(self) -> &'static str {
        match self {
            Self::PositionClosed => "rad",
            Self::VelocityClosed => "rad/s",
            Self::TorqueClosed => "N·m",
            Self::IqClosed | Self::IdClosed => "A",
        }
    }

    pub const fn is_closed_loop(self) -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SysIdChannel {
    #[default]
    Target,
    #[serde(alias = "velocityFf")]
    VelocityFf,
    #[serde(alias = "torqueFf")]
    TorqueFf,
}

impl SysIdChannel {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "velocityff" | "velocity_ff" => Self::VelocityFf,
            "torqueff" | "torque_ff" | "effortff" | "effort_ff" => Self::TorqueFf,
            _ => Self::Target,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Target => "target",
            Self::VelocityFf => "velocity_ff",
            Self::TorqueFf => "torque_ff",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SysIdSpacing {
    #[default]
    Log,
    Linear,
}

impl SysIdSpacing {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "linear" | "lin" => Self::Linear,
            _ => Self::Log,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Log => "log",
            Self::Linear => "linear",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SysIdViewMode {
    #[default]
    Measured,
    OpenLoop,
    Sensitivity,
}

impl SysIdViewMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "open_loop" | "open" | "loop" => Self::OpenLoop,
            "sensitivity" | "sens" => Self::Sensitivity,
            _ => Self::Measured,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::OpenLoop => "open_loop",
            Self::Sensitivity => "sensitivity",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SysIdConfig {
    #[serde(default)]
    pub preset: SysIdPreset,
    #[serde(default = "default_mode")]
    pub mode: i8,
    #[serde(default)]
    pub excitation_channel: SysIdChannel,
    #[serde(default = "default_input_signal")]
    pub input_signal: String,
    #[serde(default = "default_output_signal")]
    pub output_signal: String,
    #[serde(default)]
    pub spacing: SysIdSpacing,
    #[serde(default = "default_start_hz")]
    pub start_hz: f64,
    #[serde(default = "default_end_hz")]
    pub end_hz: f64,
    #[serde(default = "default_points")]
    pub points: u32,
    #[serde(default = "default_step_hz")]
    pub step_hz: f64,
    #[serde(default = "default_dwell_s")]
    pub dwell_s: f64,
    #[serde(default = "default_settle_s")]
    pub settle_s: f64,
    #[serde(default = "default_amplitude")]
    pub amplitude: f64,
    #[serde(default)]
    pub offset: f64,
    #[serde(default = "default_auto_disable")]
    pub auto_disable: bool,
}

fn default_mode() -> i8 {
    9
}
fn default_input_signal() -> String {
    "excitation".into()
}
fn default_output_signal() -> String {
    "output_velocity_rad_s".into()
}
fn default_start_hz() -> f64 {
    0.5
}
fn default_end_hz() -> f64 {
    50.0
}
fn default_points() -> u32 {
    25
}
fn default_step_hz() -> f64 {
    2.0
}
fn default_dwell_s() -> f64 {
    0.8
}
fn default_settle_s() -> f64 {
    0.2
}
fn default_amplitude() -> f64 {
    1.0
}
fn default_auto_disable() -> bool {
    true
}

impl Default for SysIdConfig {
    fn default() -> Self {
        Self {
            preset: SysIdPreset::VelocityClosed,
            mode: default_mode(),
            excitation_channel: SysIdChannel::Target,
            input_signal: default_input_signal(),
            output_signal: default_output_signal(),
            spacing: SysIdSpacing::Log,
            start_hz: default_start_hz(),
            end_hz: default_end_hz(),
            points: default_points(),
            step_hz: default_step_hz(),
            dwell_s: default_dwell_s(),
            settle_s: default_settle_s(),
            amplitude: default_amplitude(),
            offset: 0.0,
            auto_disable: default_auto_disable(),
        }
    }
}

impl SysIdConfig {
    pub fn sync_preset_bindings(&mut self) {
        self.mode = self.preset.mode();
        self.excitation_channel = SysIdChannel::Target;
        self.input_signal = "excitation".into();
        self.output_signal = self.preset.output_signal().into();
    }

    pub fn apply_preset(&mut self, preset: SysIdPreset) {
        self.preset = preset;
        match preset {
            SysIdPreset::PositionClosed => {
                self.start_hz = 0.2;
                self.end_hz = 25.0;
                self.amplitude = 0.1;
            }
            SysIdPreset::VelocityClosed => {
                self.start_hz = 0.5;
                self.end_hz = 50.0;
                self.amplitude = 1.0;
                self.offset = 0.0;
            }
            SysIdPreset::TorqueClosed => {
                self.start_hz = 1.0;
                self.end_hz = 100.0;
                self.amplitude = 0.5;
                self.offset = 0.0;
            }
            SysIdPreset::IqClosed | SysIdPreset::IdClosed => {
                self.start_hz = 2.0;
                self.end_hz = 200.0;
                self.amplitude = 0.5;
                self.offset = 0.0;
            }
        }
        self.sanitize();
    }

    pub fn sanitize(&mut self) {
        self.sync_preset_bindings();
        if !self.start_hz.is_finite() {
            self.start_hz = default_start_hz();
        }
        self.start_hz = self.start_hz.clamp(MIN_FREQ_HZ, MAX_FREQ_HZ - 0.05);
        if !self.end_hz.is_finite() {
            self.end_hz = default_end_hz();
        }
        self.end_hz = self.end_hz.clamp(self.start_hz + 0.05, MAX_FREQ_HZ);
        self.points = self.points.clamp(2, MAX_SWEEP_POINTS as u32);
        if !self.step_hz.is_finite() {
            self.step_hz = default_step_hz();
        }
        self.step_hz = self.step_hz.clamp(0.05, 500.0);
        if !self.dwell_s.is_finite() {
            self.dwell_s = default_dwell_s();
        }
        self.dwell_s = self.dwell_s.clamp(MIN_DWELL_S, MAX_DWELL_S);
        if !self.settle_s.is_finite() {
            self.settle_s = default_settle_s();
        }
        self.settle_s = self.settle_s.clamp(0.0, MAX_SETTLE_S);
        if !self.amplitude.is_finite() {
            self.amplitude = default_amplitude();
        }
        self.amplitude = self.amplitude.abs().clamp(1e-4, 1000.0);
        if !self.offset.is_finite() {
            self.offset = 0.0;
        }
    }

    pub fn frequency_grid(&self) -> Vec<f64> {
        let f0 = self.start_hz.clamp(MIN_FREQ_HZ, MAX_FREQ_HZ - 0.05);
        let f1 = self.end_hz.clamp(f0 + 0.05, MAX_FREQ_HZ);
        match self.spacing {
            SysIdSpacing::Log => {
                let n = (self.points as usize).clamp(2, MAX_SWEEP_POINTS);
                let ratio = f1 / f0;
                (0..n)
                    .map(|i| {
                        let u = i as f64 / (n - 1) as f64;
                        let f = f0 * ratio.powf(u);
                        (f * 10_000.0).round() / 10_000.0
                    })
                    .collect()
            }
            SysIdSpacing::Linear => {
                let step = self.step_hz.clamp(0.05, 500.0);
                let mut out: Vec<f64> = Vec::new();
                let mut idx = 0usize;
                while idx < MAX_SWEEP_POINTS {
                    let f = f0 + idx as f64 * step;
                    if f >= f1 - 1e-6 {
                        if out.last().is_none_or(|&prev| (f1 - prev).abs() > 1e-6) {
                            out.push((f1 * 10_000.0).round() / 10_000.0);
                        }
                        break;
                    }
                    out.push((f * 10_000.0).round() / 10_000.0);
                    idx += 1;
                }
                if out.len() < 2 {
                    out = vec![f0, f1];
                }
                out
            }
        }
    }

    pub fn estimated_total_s(&self) -> f64 {
        let count = self.frequency_grid().len() as f64;
        count * (self.settle_s + self.dwell_s)
    }

    pub fn update_from_json(&mut self, patch: &serde_json::Map<String, Value>) {
        if let Some(raw) = patch.get("preset").and_then(Value::as_str) {
            let preset = SysIdPreset::parse(raw);
            if patch.get("applyPresetDefaults") != Some(&json!(false)) {
                self.apply_preset(preset);
            } else {
                self.preset = preset;
            }
        }
        if let Some(s) = patch.get("spacing").and_then(Value::as_str) {
            self.spacing = SysIdSpacing::parse(s);
        }
        if let Some(v) = patch.get("startHz").and_then(crate::json_number) {
            self.start_hz = v;
        }
        if let Some(v) = patch.get("endHz").and_then(crate::json_number) {
            self.end_hz = v;
        }
        if let Some(v) = patch.get("points").and_then(crate::json_number) {
            self.points = v.round().clamp(2.0, MAX_SWEEP_POINTS as f64) as u32;
        }
        if let Some(v) = patch.get("stepHz").and_then(crate::json_number) {
            self.step_hz = v;
        }
        if let Some(v) = patch.get("dwellS").and_then(crate::json_number) {
            self.dwell_s = v;
        }
        if let Some(v) = patch.get("settleS").and_then(crate::json_number) {
            self.settle_s = v;
        }
        if let Some(v) = patch.get("amplitude").and_then(crate::json_number) {
            self.amplitude = v;
        }
        if let Some(v) = patch.get("offset").and_then(crate::json_number) {
            self.offset = v;
        }
        if let Some(b) = patch.get("autoDisable").and_then(Value::as_bool) {
            self.auto_disable = b;
        }
        self.sanitize();
    }

    pub fn hash_into(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.preset.hash(h);
        self.mode.hash(h);
        self.excitation_channel.hash(h);
        self.input_signal.hash(h);
        self.output_signal.hash(h);
        self.spacing.hash(h);
        self.start_hz.to_bits().hash(h);
        self.end_hz.to_bits().hash(h);
        self.points.hash(h);
        self.step_hz.to_bits().hash(h);
        self.dwell_s.to_bits().hash(h);
        self.settle_s.to_bits().hash(h);
        self.amplitude.to_bits().hash(h);
        self.offset.to_bits().hash(h);
        self.auto_disable.hash(h);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SysIdPoint {
    pub hz: f64,
    pub re: f64,
    pub im: f64,
    pub mag_db: f64,
    pub phase_deg: f64,
    pub coherence: f64,
    pub input_amp: f64,
    pub output_amp: f64,
    pub samples: u32,
    pub sample_hz: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SysIdPlotPoint {
    pub hz: f64,
    pub re: f64,
    pub im: f64,
    pub mag_db: f64,
    pub mag_linear: f64,
    pub phase_deg: f64,
    pub coherence: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SysIdMetrics {
    pub dc_gain_db: Option<f64>,
    pub bandwidth_3db_hz: Option<f64>,
    pub peak_gain_db: Option<f64>,
    pub peak_freq_hz: Option<f64>,
    pub crossover_hz: Option<f64>,
    pub phase_margin_deg: Option<f64>,
    pub gain_margin_db: Option<f64>,
    pub phase_cross_hz: Option<f64>,
    pub sensitivity_peak_db: Option<f64>,
    pub sensitivity_peak_hz: Option<f64>,
    pub low_freq_sensitivity_db: Option<f64>,
    pub mean_coherence: Option<f64>,
    pub mean_sample_hz: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SysIdSnapshot {
    pub label: String,
    pub timestamp: String,
    pub config: SysIdConfig,
    pub points: Vec<SysIdPoint>,
    pub metrics: SysIdMetrics,
}

#[derive(Clone, Copy, Debug)]
struct SineFit {
    re: f64,
    im: f64,
    amp: f64,
    r2: f64,
}

fn solve_3x3(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    for col in 0..3 {
        let mut pivot = col;
        let mut best = a[col][col].abs();
        for (row, item) in a.iter().enumerate().skip(col + 1) {
            let v = item[col].abs();
            if v > best {
                best = v;
                pivot = row;
            }
        }
        if best < 1e-12 {
            return None;
        }
        if pivot != col {
            a.swap(col, pivot);
            b.swap(col, pivot);
        }
        let diag = a[col][col];
        for row in (col + 1)..3 {
            let factor = a[row][col] / diag;
            a[row][col] = 0.0;
            for k in (col + 1)..3 {
                a[row][k] -= factor * a[col][k];
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = [0.0; 3];
    for i in (0..3).rev() {
        let mut sum = b[i];
        for k in (i + 1)..3 {
            sum -= a[i][k] * x[k];
        }
        let diag = a[i][i];
        if diag.abs() < 1e-12 {
            return None;
        }
        x[i] = sum / diag;
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

fn fit_dual_tones(
    times: &[f64],
    inputs: &[f64],
    outputs: &[f64],
    freq_hz: f64,
) -> Option<(SineFit, SineFit)> {
    let n = times.len().min(inputs.len()).min(outputs.len());
    if n < 6 || !freq_hz.is_finite() || freq_hz <= 0.0 {
        return None;
    }
    let t0 = times[0];
    let omega = std::f64::consts::TAU * freq_hz;
    let mut c_sum = 0.0_f64;
    let mut s_sum = 0.0_f64;
    let mut cc_sum = 0.0_f64;
    let mut cs_sum = 0.0_f64;
    let mut ss_sum = 0.0_f64;

    let mut aty_u = [0.0_f64; 3];
    let mut aty_y = [0.0_f64; 3];
    let mut sum_u2 = 0.0_f64;
    let mut sum_y2 = 0.0_f64;
    let mut valid = 0usize;

    for i in 0..n {
        let t = times[i];
        let u = inputs[i];
        let y = outputs[i];
        if !t.is_finite() || !u.is_finite() || !y.is_finite() {
            continue;
        }
        let (s, c) = (omega * (t - t0)).sin_cos();
        c_sum += c;
        s_sum += s;
        cc_sum += c * c;
        cs_sum += c * s;
        ss_sum += s * s;

        aty_u[0] += u;
        aty_u[1] += c * u;
        aty_u[2] += s * u;
        sum_u2 += u * u;

        aty_y[0] += y;
        aty_y[1] += c * y;
        aty_y[2] += s * y;
        sum_y2 += y * y;
        valid += 1;
    }
    if valid < 6 {
        return None;
    }
    let vf = valid as f64;
    let ata = [
        [vf, c_sum, s_sum],
        [c_sum, cc_sum, cs_sum],
        [s_sum, cs_sum, ss_sum],
    ];
    let coeff_u = solve_3x3(ata, aty_u)?;
    let coeff_y = solve_3x3(ata, aty_y)?;

    let finish = |coeff: [f64; 3], aty: [f64; 3], sum_sq: f64| -> SineFit {
        let mean = aty[0] / vf;
        let ss_tot = (sum_sq - vf * mean * mean).max(0.0);
        let explained = coeff[0] * aty[0] + coeff[1] * aty[1] + coeff[2] * aty[2];
        let ss_res = (sum_sq - explained).max(0.0);
        let r2 = if ss_tot > 1e-18 {
            (1.0 - ss_res / ss_tot).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let re = coeff[1];
        let im = -coeff[2];
        let amp = re.hypot(im);
        SineFit { re, im, amp, r2 }
    };
    Some((
        finish(coeff_u, aty_u, sum_u2),
        finish(coeff_y, aty_y, sum_y2),
    ))
}

pub fn unwrap_phase(raw_deg: f64, prev_deg: Option<f64>) -> f64 {
    let Some(prev) = prev_deg else {
        return raw_deg;
    };
    let mut out = raw_deg;
    while out - prev > 180.0 {
        out -= 360.0;
    }
    while out - prev < -180.0 {
        out += 360.0;
    }
    out
}

pub fn estimate_frequency_point(
    times: &[f64],
    inputs: &[f64],
    outputs: &[f64],
    freq_hz: f64,
    prev_phase_deg: Option<f64>,
) -> Option<SysIdPoint> {
    let (u, y) = fit_dual_tones(times, inputs, outputs, freq_hz)?;
    let denom = u.re * u.re + u.im * u.im;
    if denom < 1e-14 {
        return None;
    }
    let re = (y.re * u.re + y.im * u.im) / denom;
    let im = (y.im * u.re - y.re * u.im) / denom;
    let mag = re.hypot(im);
    let mag_db = 20.0 * mag.max(1e-12).log10();
    let raw_phase = im.atan2(re).to_degrees();
    let phase_deg = unwrap_phase(raw_phase, prev_phase_deg);
    let coherence = (u.r2 * y.r2).clamp(0.0, 1.0);
    let span = times
        .last()
        .zip(times.first())
        .map(|(a, b)| (a - b).max(0.0))
        .unwrap_or(0.0);
    let sample_hz = if span > 1e-6 && times.len() > 1 {
        (times.len() - 1) as f64 / span
    } else {
        0.0
    };
    Some(SysIdPoint {
        hz: freq_hz,
        re,
        im,
        mag_db,
        phase_deg,
        coherence,
        input_amp: u.amp,
        output_amp: y.amp,
        samples: times.len() as u32,
        sample_hz,
    })
}

pub fn derived_points(points: &[SysIdPoint], view: SysIdViewMode) -> Vec<SysIdPlotPoint> {
    let mut out = Vec::with_capacity(points.len());
    let mut prev_phase = None;
    for p in points {
        let (re, im) = match view {
            SysIdViewMode::Measured => (p.re, p.im),
            SysIdViewMode::OpenLoop => {
                let dr = 1.0 - p.re;
                let di = -p.im;
                let denom = dr * dr + di * di;
                if denom < 1e-8 {
                    continue;
                }
                ((p.re * dr - p.im * p.im) / denom, p.im / denom)
            }
            SysIdViewMode::Sensitivity => (1.0 - p.re, -p.im),
        };
        if !re.is_finite() || !im.is_finite() {
            continue;
        }
        let mag_linear = re.hypot(im);
        let mag_db = 20.0 * mag_linear.max(1e-12).log10();
        let phase_deg = match view {
            SysIdViewMode::Measured => p.phase_deg,
            SysIdViewMode::OpenLoop | SysIdViewMode::Sensitivity => {
                let raw = im.atan2(re).to_degrees();
                let unwrapped = unwrap_phase(raw, prev_phase);
                prev_phase = Some(unwrapped);
                unwrapped
            }
        };
        out.push(SysIdPlotPoint {
            hz: p.hz,
            re,
            im,
            mag_db,
            mag_linear,
            phase_deg,
            coherence: p.coherence,
        });
    }
    out
}

fn log_interp_freq(f0: f64, f1: f64, frac: f64) -> f64 {
    if f0 > 0.0 && f1 > 0.0 {
        10.0_f64.powf(f0.log10() + frac * (f1.log10() - f0.log10()))
    } else {
        f0 + frac * (f1 - f0)
    }
}

pub fn compute_metrics(points: &[SysIdPoint]) -> SysIdMetrics {
    if points.is_empty() {
        return SysIdMetrics::default();
    }
    let mut m = SysIdMetrics::default();
    let dc_db = points[0].mag_db;
    m.dc_gain_db = Some(dc_db);

    let mut peak = (f64::NEG_INFINITY, points[0].hz);
    let mut coh_sum = 0.0;
    let mut fs_sum = 0.0;
    let mut fs_count = 0usize;
    for p in points {
        if p.mag_db > peak.0 {
            peak = (p.mag_db, p.hz);
        }
        coh_sum += p.coherence;
        if p.sample_hz > 0.0 {
            fs_sum += p.sample_hz;
            fs_count += 1;
        }
    }
    m.peak_gain_db = Some(peak.0);
    m.peak_freq_hz = Some(peak.1);
    m.mean_coherence = Some(coh_sum / points.len() as f64);
    if fs_count > 0 {
        m.mean_sample_hz = Some(fs_sum / fs_count as f64);
    }

    let bw_thresh = dc_db - 3.0;
    for w in points.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if a.mag_db >= bw_thresh && b.mag_db <= bw_thresh && (a.mag_db - b.mag_db).abs() > 1e-9 {
            let frac = ((a.mag_db - bw_thresh) / (a.mag_db - b.mag_db)).clamp(0.0, 1.0);
            m.bandwidth_3db_hz = Some(log_interp_freq(a.hz, b.hz, frac));
            break;
        }
    }

    let open = derived_points(points, SysIdViewMode::OpenLoop);
    for w in open.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if a.mag_db >= 0.0 && b.mag_db <= 0.0 && (a.mag_db - b.mag_db).abs() > 1e-9 {
            let frac = (a.mag_db / (a.mag_db - b.mag_db)).clamp(0.0, 1.0);
            let fc = log_interp_freq(a.hz, b.hz, frac);
            let phase_c = a.phase_deg + frac * (b.phase_deg - a.phase_deg);
            let mut norm_phase = phase_c;
            while norm_phase > 90.0 {
                norm_phase -= 360.0;
            }
            while norm_phase <= -270.0 {
                norm_phase += 360.0;
            }
            m.crossover_hz = Some(fc);
            m.phase_margin_deg = Some(180.0 + norm_phase);
            break;
        }
    }
    for w in open.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let crossed = (a.phase_deg >= -180.0 && b.phase_deg <= -180.0)
            || (a.phase_deg <= -180.0 && b.phase_deg >= -180.0);
        if crossed && (a.phase_deg - b.phase_deg).abs() > 1e-9 {
            let frac = ((-180.0 - a.phase_deg) / (b.phase_deg - a.phase_deg)).clamp(0.0, 1.0);
            let f180 = log_interp_freq(a.hz, b.hz, frac);
            let mag180 = a.mag_db + frac * (b.mag_db - a.mag_db);
            m.phase_cross_hz = Some(f180);
            m.gain_margin_db = Some(-mag180);
            break;
        }
    }

    let sens = derived_points(points, SysIdViewMode::Sensitivity);
    if let Some(first) = sens.first() {
        m.low_freq_sensitivity_db = Some(first.mag_db);
        let mut max_s = (f64::NEG_INFINITY, first.hz);
        for p in &sens {
            if p.mag_db > max_s.0 {
                max_s = (p.mag_db, p.hz);
            }
        }
        m.sensitivity_peak_db = Some(max_s.0);
        m.sensitivity_peak_hz = Some(max_s.1);
    }

    m
}

pub fn export_csv(points: &[SysIdPoint], config: &SysIdConfig) -> String {
    let open = derived_points(points, SysIdViewMode::OpenLoop);
    let sens = derived_points(points, SysIdViewMode::Sensitivity);
    let mut csv = String::from(
        "freq_hz,measured_mag_db,measured_phase_deg,measured_re,measured_im,coherence,open_loop_mag_db,open_loop_phase_deg,sensitivity_mag_db,samples,sample_hz,input_signal,output_signal\n",
    );
    let mut open_idx = 0usize;
    let mut sens_idx = 0usize;
    for p in points {
        while open_idx < open.len() && open[open_idx].hz < p.hz - 1e-9 {
            open_idx += 1;
        }
        let l = open.get(open_idx).filter(|q| (q.hz - p.hz).abs() < 1e-9);
        while sens_idx < sens.len() && sens[sens_idx].hz < p.hz - 1e-9 {
            sens_idx += 1;
        }
        let s = sens.get(sens_idx).filter(|q| (q.hz - p.hz).abs() < 1e-9);
        let l_db = l.map(|q| format!("{:.4}", q.mag_db)).unwrap_or_default();
        let l_ph = l.map(|q| format!("{:.3}", q.phase_deg)).unwrap_or_default();
        let s_db = s.map(|q| format!("{:.4}", q.mag_db)).unwrap_or_default();
        csv.push_str(&format!(
            "{:.5},{:.4},{:.3},{:.6},{:.6},{:.4},{},{},{},{},{:.1},{},{}\n",
            p.hz,
            p.mag_db,
            p.phase_deg,
            p.re,
            p.im,
            p.coherence,
            l_db,
            l_ph,
            s_db,
            p.samples,
            p.sample_hz,
            config.input_signal,
            config.output_signal
        ));
    }
    csv
}

#[derive(Clone, Debug)]
pub enum SysIdStepEvent {
    None,
    PointMeasured(SysIdPoint),
    Completed(Vec<SysIdPoint>),
}

#[derive(Clone, Debug)]
pub struct SysIdRunner {
    pub config: SysIdConfig,
    pub freqs: Vec<f64>,
    pub step_index: usize,
    pub phase_rad: f64,
    pub step_elapsed_s: f64,
    pub in_settle: bool,
    pub points: Vec<SysIdPoint>,
    pub live_metrics: SysIdMetrics,
    step_start_t: Option<f64>,
    sample_times: Vec<f64>,
    sample_inputs: Vec<f64>,
    sample_outputs: Vec<f64>,
}

impl SysIdRunner {
    pub fn new(mut config: SysIdConfig) -> Self {
        config.sanitize();
        let freqs = config.frequency_grid();
        let in_settle = config.settle_s > 1e-6;
        Self {
            config,
            freqs,
            step_index: 0,
            phase_rad: 0.0,
            step_elapsed_s: 0.0,
            in_settle,
            points: Vec::new(),
            live_metrics: SysIdMetrics::default(),
            step_start_t: None,
            sample_times: Vec::with_capacity(2048),
            sample_inputs: Vec::with_capacity(2048),
            sample_outputs: Vec::with_capacity(2048),
        }
    }

    pub fn current_freq_hz(&self) -> f64 {
        self.freqs
            .get(self.step_index)
            .copied()
            .or_else(|| self.freqs.last().copied())
            .unwrap_or(self.config.start_hz)
    }

    pub fn total_steps(&self) -> usize {
        self.freqs.len()
    }

    pub fn progress_pct(&self) -> f64 {
        if self.freqs.is_empty() {
            return 100.0;
        }
        let step_dur = (self.config.settle_s + self.config.dwell_s).max(1e-6);
        let frac = (self.step_elapsed_s / step_dur).clamp(0.0, 1.0);
        ((self.step_index as f64 + frac) / self.freqs.len() as f64 * 100.0).clamp(0.0, 100.0)
    }

    pub fn anchor_start(&mut self, t_s: f64) {
        if self.step_start_t.is_none() && t_s.is_finite() {
            self.step_start_t = Some(t_s);
        }
    }

    pub fn excitation_at(&self, t_s: f64) -> f64 {
        let Some(t0) = self.step_start_t else {
            return self.config.offset;
        };
        let dt = (t_s - t0).max(0.0);
        let phase = self.phase_rad + std::f64::consts::TAU * self.current_freq_hz() * dt;
        self.config.offset + self.config.amplitude * phase.sin()
    }

    pub fn push_sample(&mut self, t_s: f64, u_val: f64, y_val: f64) -> SysIdStepEvent {
        if self.step_index >= self.freqs.len() || !t_s.is_finite() {
            return SysIdStepEvent::None;
        }
        let start = *self.step_start_t.get_or_insert(t_s);
        let elapsed = (t_s - start).max(0.0);
        self.step_elapsed_s = elapsed;

        if elapsed < self.config.settle_s {
            self.in_settle = true;
            return SysIdStepEvent::None;
        }
        self.in_settle = false;

        if u_val.is_finite() && y_val.is_finite() {
            self.sample_times.push(t_s);
            self.sample_inputs.push(u_val);
            self.sample_outputs.push(y_val);
        }

        if elapsed < self.config.settle_s + self.config.dwell_s {
            return SysIdStepEvent::None;
        }

        let freq = self.freqs[self.step_index];
        let prev_phase = self.points.last().map(|p| p.phase_deg);
        let measured = estimate_frequency_point(
            &self.sample_times,
            &self.sample_inputs,
            &self.sample_outputs,
            freq,
            prev_phase,
        );
        self.sample_times.clear();
        self.sample_inputs.clear();
        self.sample_outputs.clear();
        self.phase_rad = (self.phase_rad + std::f64::consts::TAU * freq * elapsed)
            .rem_euclid(std::f64::consts::TAU);
        self.step_index += 1;
        self.step_start_t = Some(t_s);
        self.step_elapsed_s = 0.0;
        self.in_settle = self.config.settle_s > 1e-6;

        if let Some(pt) = measured {
            self.points.push(pt.clone());
            self.live_metrics = compute_metrics(&self.points);
            if self.step_index >= self.freqs.len() {
                return SysIdStepEvent::Completed(self.points.clone());
            }
            return SysIdStepEvent::PointMeasured(pt);
        }

        if self.step_index >= self.freqs.len() {
            return SysIdStepEvent::Completed(self.points.clone());
        }
        SysIdStepEvent::None
    }
}

#[derive(Clone, Debug, Default)]
pub struct SysIdRuntime {
    pub config: SysIdConfig,
    pub phase: String,
    pub runner: Option<SysIdRunner>,
    pub points: Vec<SysIdPoint>,
    pub metrics: SysIdMetrics,
    pub reference: Option<SysIdSnapshot>,
    pub last_error: Option<String>,
    pub last_csv_path: Option<String>,
    pub revision: u64,
}

impl SysIdRuntime {
    pub fn new() -> Self {
        Self {
            config: SysIdConfig::default(),
            phase: "idle".into(),
            runner: None,
            points: Vec::new(),
            metrics: SysIdMetrics::default(),
            reference: None,
            last_error: None,
            last_csv_path: None,
            revision: 1,
        }
    }

    pub fn running(&self) -> bool {
        self.runner.is_some()
    }

    pub fn start(&mut self) {
        self.config.sanitize();
        self.runner = Some(SysIdRunner::new(self.config.clone()));
        self.points.clear();
        self.metrics = SysIdMetrics::default();
        self.last_error = None;
        self.phase = "enabling".into();
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn stop(&mut self, aborted_reason: Option<String>) {
        if let Some(runner) = self.runner.take()
            && !runner.points.is_empty()
        {
            self.points = runner.points;
            self.metrics = compute_metrics(&self.points);
        }
        self.phase = if aborted_reason.is_some() {
            "aborted".into()
        } else if !self.points.is_empty() {
            "completed".into()
        } else {
            "idle".into()
        };
        self.last_error = aborted_reason;
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn clear(&mut self) {
        if self.running() {
            return;
        }
        self.points.clear();
        self.metrics = SysIdMetrics::default();
        self.phase = "idle".into();
        self.last_error = None;
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn pin_reference(&mut self, label: String, timestamp: String) -> Result<(), String> {
        if self.points.is_empty() {
            return Err("暂无可保存的辨识曲线".into());
        }
        self.reference = Some(SysIdSnapshot {
            label,
            timestamp,
            config: self.config.clone(),
            points: self.points.clone(),
            metrics: self.metrics.clone(),
        });
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }

    pub fn clear_reference(&mut self) {
        self.reference = None;
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn to_json(&self) -> Value {
        let (
            running,
            grid_count,
            step_index,
            total_steps,
            current_hz,
            in_settle,
            progress_pct,
            live_points,
            metrics,
        ) = if let Some(r) = &self.runner {
            (
                true,
                r.total_steps(),
                r.step_index.min(r.total_steps()),
                r.total_steps(),
                r.current_freq_hz(),
                r.in_settle,
                r.progress_pct(),
                &r.points,
                &r.live_metrics,
            )
        } else {
            let freqs = self.config.frequency_grid();
            (
                false,
                freqs.len(),
                self.points.len(),
                freqs.len(),
                0.0,
                false,
                if self.phase == "completed" {
                    100.0
                } else {
                    0.0
                },
                &self.points,
                &self.metrics,
            )
        };
        let estimated_total_s = self.config.settle_s.max(0.0) * grid_count as f64
            + self.config.dwell_s.max(MIN_DWELL_S) * grid_count as f64;
        json!({
            "running": running,
            "phase": self.phase,
            "config": self.config,
            "gridCount": grid_count,
            "estimatedTotalS": estimated_total_s,
            "stepIndex": step_index,
            "totalSteps": total_steps,
            "currentHz": current_hz,
            "inSettle": in_settle,
            "progressPct": progress_pct,
            "points": live_points,
            "metrics": metrics,
            "reference": self.reference,
            "lastError": self.last_error,
            "lastCsvPath": self.last_csv_path,
            "revision": self.revision
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_order_closed_loop(f_hz: f64, fc_hz: f64) -> (f64, f64) {
        let x = f_hz / fc_hz;
        let denom = 1.0 + x * x;
        (1.0 / denom, -x / denom)
    }

    fn second_order_closed_loop(f_hz: f64, fn_hz: f64, zeta: f64) -> (f64, f64) {
        let r = f_hz / fn_hz;
        let a = 1.0 - r * r;
        let b = 2.0 * zeta * r;
        let denom = a * a + b * b;
        (a / denom, -b / denom)
    }

    #[test]
    fn linear_and_log_frequency_grids_respect_bounds_and_step() {
        let cfg = SysIdConfig {
            spacing: SysIdSpacing::Linear,
            start_hz: 1.0,
            end_hz: 5.0,
            step_hz: 1.5,
            ..Default::default()
        };
        assert_eq!(cfg.frequency_grid(), vec![1.0, 2.5, 4.0, 5.0]);

        let log_cfg = SysIdConfig {
            spacing: SysIdSpacing::Log,
            start_hz: 1.0,
            end_hz: 100.0,
            points: 5,
            ..Default::default()
        };
        let grid = log_cfg.frequency_grid();
        assert_eq!(grid.len(), 5);
        assert!((grid[0] - 1.0).abs() < 1e-4);
        assert!((grid[2] - 10.0).abs() < 1e-4);
        assert!((grid[4] - 100.0).abs() < 1e-4);
    }

    #[test]
    fn demodulator_recovers_exact_gain_and_phase_with_jitter_and_dc_offset() {
        let f_hz = 7.5;
        let omega = std::f64::consts::TAU * f_hz;
        let gain = 0.65;
        let phase_lag_deg = 42.0_f64;
        let lag_rad = phase_lag_deg.to_radians();

        let mut times = Vec::new();
        let mut u = Vec::new();
        let mut y = Vec::new();
        let mut t = 1.234;
        for i in 0..370 {
            let jitter = ((i * 37) % 11) as f64 * 0.00017;
            let ti = t + jitter;
            times.push(ti);
            u.push(3.5 + 1.2 * (omega * ti + 0.4).sin());
            y.push(-12.7 + 1.2 * gain * (omega * ti + 0.4 - lag_rad).sin());
            t += 0.0019;
        }
        let pt = estimate_frequency_point(&times, &u, &y, f_hz, None).unwrap();
        assert!((pt.mag_db - 20.0 * gain.log10()).abs() < 1e-3);
        assert!((pt.phase_deg + phase_lag_deg).abs() < 0.05);
        assert!(pt.coherence > 0.9999);
    }

    #[test]
    fn first_order_closed_loop_yields_exact_bandwidth_and_open_loop_phase_margin() {
        let fc = 10.0;
        let cfg = SysIdConfig {
            start_hz: 0.5,
            end_hz: 100.0,
            points: 45,
            ..Default::default()
        };
        let mut prev_phase = None;
        let points: Vec<SysIdPoint> = cfg
            .frequency_grid()
            .into_iter()
            .map(|hz| {
                let (re, im) = first_order_closed_loop(hz, fc);
                let mag_db = 20.0 * re.hypot(im).log10();
                let phase_deg = unwrap_phase(im.atan2(re).to_degrees(), prev_phase);
                prev_phase = Some(phase_deg);
                SysIdPoint {
                    hz,
                    re,
                    im,
                    mag_db,
                    phase_deg,
                    coherence: 1.0,
                    input_amp: 1.0,
                    output_amp: re.hypot(im),
                    samples: 500,
                    sample_hz: 1000.0,
                }
            })
            .collect();

        let metrics = compute_metrics(&points);
        assert!((metrics.bandwidth_3db_hz.unwrap() - fc).abs() < 0.2);
        assert!((metrics.crossover_hz.unwrap() - fc).abs() < 0.2);
        assert!((metrics.phase_margin_deg.unwrap() - 90.0).abs() < 0.5);
    }

    #[test]
    fn second_order_underdamped_metrics_extract_resonance_and_sensitivity_peak() {
        let fn_hz = 20.0;
        let zeta = 0.25;
        let cfg = SysIdConfig {
            start_hz: 1.0,
            end_hz: 100.0,
            points: 80,
            ..Default::default()
        };
        let mut prev_phase = None;
        let points: Vec<SysIdPoint> = cfg
            .frequency_grid()
            .into_iter()
            .map(|hz| {
                let (re, im) = second_order_closed_loop(hz, fn_hz, zeta);
                let mag_db = 20.0 * re.hypot(im).log10();
                let phase_deg = unwrap_phase(im.atan2(re).to_degrees(), prev_phase);
                prev_phase = Some(phase_deg);
                SysIdPoint {
                    hz,
                    re,
                    im,
                    mag_db,
                    phase_deg,
                    coherence: 0.99,
                    input_amp: 1.0,
                    output_amp: re.hypot(im),
                    samples: 500,
                    sample_hz: 1000.0,
                }
            })
            .collect();

        let metrics = compute_metrics(&points);
        let expected_mr = 20.0 * (1.0 / (2.0 * zeta * (1.0 - zeta * zeta).sqrt())).log10();
        assert!((metrics.peak_gain_db.unwrap() - expected_mr).abs() < 0.2);
        assert!(metrics.sensitivity_peak_db.unwrap() > 4.0);
        assert!(
            metrics.phase_margin_deg.unwrap() > 20.0 && metrics.phase_margin_deg.unwrap() < 35.0
        );
    }

    #[test]
    fn runner_completes_one_shot_sweep_and_exports_csv() {
        let cfg = SysIdConfig {
            spacing: SysIdSpacing::Linear,
            start_hz: 2.0,
            end_hz: 6.0,
            step_hz: 2.0,
            settle_s: 0.1,
            dwell_s: 0.5,
            amplitude: 2.0,
            offset: 1.0,
            ..Default::default()
        };
        let mut runner = SysIdRunner::new(cfg.clone());
        runner.anchor_start(0.0);
        let fc = 4.0;
        let dt = 0.002;
        let mut y_state = 1.0;
        let alpha = dt / (1.0 / (std::f64::consts::TAU * fc) + dt);
        let mut completed = None;

        for step in 0..2000 {
            let t = step as f64 * dt;
            let u = runner.excitation_at(t);
            y_state += alpha * (u - y_state);
            if let SysIdStepEvent::Completed(pts) = runner.push_sample(t, u, y_state) {
                completed = Some(pts);
                break;
            }
        }
        let pts = completed.expect("sweep should finish without looping");
        assert_eq!(pts.len(), 3);
        assert!((pts[1].hz - 4.0).abs() < 1e-4);
        assert!((pts[1].mag_db + 3.01).abs() < 0.35);
        assert!(pts[1].coherence > 0.99);

        let csv = export_csv(&pts, &cfg);
        assert!(csv.starts_with("freq_hz,measured_mag_db,"));
        assert_eq!(csv.lines().count(), 4);
    }
}
