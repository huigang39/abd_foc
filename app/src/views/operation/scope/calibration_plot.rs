use crate::{
    app::scope::PlotAxes,
    gui::{self, Ui},
    toolkit::{Color, Font, Painter, Rect, Sizing, Style},
    widgets as w,
};
use abd_core::{
    CalibrationBackup, CommissioningAction, ParameterSnapshot, RuntimeSnapshot, Sample,
    gravity::GravityStatus,
    scope::{LinePattern, Signal},
};
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CalibrationScopeKind {
    Commission(CommissioningAction),
    Gravity,
}

impl CalibrationScopeKind {
    pub fn tab_name(self) -> &'static str {
        match self {
            Self::Commission(CommissioningAction::ElectricalZero) => "电角度校准",
            Self::Commission(CommissioningAction::OriginalEncoder) => "联合校准",
            Self::Commission(CommissioningAction::Gongwang) => "全部标定",
            Self::Commission(CommissioningAction::EncoderMotor) => "电机轴标定",
            Self::Commission(CommissioningAction::EncoderOutput) => "输出轴标定",
            Self::Commission(CommissioningAction::Jingang) => "金刚标定",
            Self::Commission(CommissioningAction::OutputZero) => "输出轴标零",
            Self::Commission(CommissioningAction::LoadTorqueZero) => "力矩标零",
            Self::Commission(CommissioningAction::TorqueRipple) => "倍频辨识",
            Self::Commission(CommissioningAction::Friction) => "摩擦辨识",
            Self::Gravity => "重力辨识",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Commission(action) => action.label(),
            Self::Gravity => "单摆重力辨识",
        }
    }

    pub fn live_signal_panels(self, effort_unit: &str) -> Vec<(String, Vec<Signal>)> {
        match self {
            Self::Commission(CommissioningAction::ElectricalZero) => vec![
                ("电角度观测".into(), vec![Signal::ElectricalAngle]),
                ("相电流与电机位置".into(), vec![Signal::QCurrent, Signal::MotorPosition]),
            ],
            Self::Commission(
                CommissioningAction::OriginalEncoder
                | CommissioningAction::Gongwang
                | CommissioningAction::Jingang,
            ) => vec![
                (
                    "电角度与轴位置".into(),
                    vec![Signal::ElectricalAngle, Signal::MotorPosition, Signal::Position],
                ),
                ("转速与电流".into(), vec![Signal::MotorSpeed, Signal::QCurrent]),
            ],
            Self::Commission(CommissioningAction::EncoderMotor) => vec![
                (
                    "电角度与电机位置".into(),
                    vec![Signal::ElectricalAngle, Signal::MotorPosition],
                ),
                ("转速与电流".into(), vec![Signal::MotorSpeed, Signal::QCurrent]),
            ],
            Self::Commission(CommissioningAction::EncoderOutput) => vec![
                (
                    "输出轴与电机位置".into(),
                    vec![Signal::Position, Signal::MotorPosition, Signal::ElectricalAngle],
                ),
                ("转速与电流".into(), vec![Signal::MotorSpeed, Signal::QCurrent]),
            ],
            Self::Commission(CommissioningAction::OutputZero) => vec![(
                "输出轴位置观测".into(),
                vec![Signal::Position, Signal::MotorPosition],
            )],
            Self::Commission(CommissioningAction::LoadTorqueZero) => vec![
                ("负载力矩传感器".into(), vec![Signal::LoadTorque]),
                ("转速与位置".into(), vec![Signal::MotorSpeed, Signal::Position]),
            ],
            Self::Commission(CommissioningAction::TorqueRipple) => vec![
                (
                    "负载力矩与电磁力矩".into(),
                    vec![Signal::LoadTorque, Signal::ElectromagneticTorque],
                ),
                (
                    "电角度与电流".into(),
                    vec![Signal::ElectricalAngle, Signal::QCurrent, Signal::MotorSpeed],
                ),
            ],
            Self::Commission(CommissioningAction::Friction) => vec![
                ("出轴转速跟踪".into(), vec![Signal::MotorSpeed, Signal::SpeedTarget]),
                ("空载 q 轴电流".into(), vec![Signal::QCurrent]),
            ],
            Self::Gravity => {
                let effort = if effort_unit == "A" {
                    vec![Signal::QCurrent]
                } else {
                    vec![Signal::LoadTorque, Signal::QCurrent]
                };
                vec![
                    ("单摆位置跟踪".into(), vec![Signal::Position, Signal::PositionTarget]),
                    ("辨识力矩 / 电流".into(), effort),
                ]
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum CalibrationReviewBadge {
    #[default]
    Running,
    Pending,
    Committed,
    Discarded,
}

#[derive(Clone, Debug)]
pub(crate) struct FrictionModelParams {
    pub coulomb_a: f64,
    pub viscous_a_s: f64,
    pub transition_rad_s: f64,
    pub static_pos_a: f64,
    pub static_neg_a: f64,
    pub stribeck_rad_s: f64,
    pub max_speed_rad_s: f64,
}

impl FrictionModelParams {
    pub fn evaluate(&self, omega: f64, smooth_zero: bool) -> (f64, f64, f64, f64) {
        if !omega.is_finite() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let sign = if omega > 0.0 {
            1.0
        } else if omega < 0.0 {
            -1.0
        } else {
            0.0
        };
        let gate = if smooth_zero {
            let trans = self.transition_rad_s.max(1e-4);
            (omega.abs() / trans).clamp(0.0, 1.0)
        } else if omega.abs() < 1e-9 {
            0.0
        } else {
            1.0
        };
        let coulomb = self.coulomb_a * sign * gate;
        let static_peak = if omega >= 0.0 {
            self.static_pos_a
        } else {
            self.static_neg_a
        };
        let stribeck_excess = (static_peak - self.coulomb_a).max(0.0);
        let stribeck_decay = if self.stribeck_rad_s > 1e-6 && stribeck_excess > 0.0 {
            (-omega.abs() / self.stribeck_rad_s).exp()
        } else {
            0.0
        };
        let stribeck = stribeck_excess * stribeck_decay * sign * gate;
        let viscous = self.viscous_a_s * omega;
        let total = coulomb + stribeck + viscous;
        (total, coulomb, viscous, stribeck)
    }

    pub fn low_speed_peak(&self, smooth_zero: bool) -> (f64, f64) {
        let limit = (self.stribeck_rad_s * 2.5)
            .max(self.transition_rad_s * 3.0)
            .clamp(0.2, self.max_speed_rad_s.max(1.0));
        let mut best_w = self.transition_rad_s.max(0.05).min(limit);
        let mut best_y = self.evaluate(best_w, smooth_zero).0;
        for i in 1..=160 {
            let w = limit * (i as f64 / 160.0);
            let y = self.evaluate(w, smooth_zero).0;
            if y > best_y {
                best_y = y;
                best_w = w;
            }
        }
        (best_w, best_y)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum SeriesColor {
    Blue,
    Green,
    Amber,
    Purple,
    Cyan,
}

impl SeriesColor {
    pub fn resolve(self, dark: bool) -> Color {
        match (self, dark) {
            (Self::Blue, true) => Color::rgb(0.33, 0.62, 0.97),
            (Self::Blue, false) => Color::rgb(0.11, 0.44, 0.88),
            (Self::Green, true) => Color::rgb(0.42, 0.78, 0.45),
            (Self::Green, false) => Color::rgb(0.14, 0.60, 0.24),
            (Self::Amber, true) => Color::rgb(0.90, 0.71, 0.24),
            (Self::Amber, false) => Color::rgb(0.80, 0.52, 0.04),
            (Self::Purple, true) => Color::rgb(0.71, 0.53, 0.95),
            (Self::Purple, false) => Color::rgb(0.53, 0.30, 0.82),
            (Self::Cyan, true) => Color::rgb(0.24, 0.78, 0.82),
            (Self::Cyan, false) => Color::rgb(0.06, 0.56, 0.64),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ModelCurve {
    pub label: String,
    pub short_name: String,
    pub color: SeriesColor,
    pub pattern: LinePattern,
    pub width: f32,
    pub points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug)]
pub(crate) struct HighlightZone {
    pub x_range: (f64, f64),
    pub y_range: Option<(f64, f64)>,
    pub label: String,
    pub label_at: (f64, f64),
}

#[derive(Clone, Debug)]
pub(crate) struct CalibrationChart {
    pub title: String,
    pub subtitle: String,
    pub x_label: String,
    pub y_label: String,
    pub x_symbol: String,
    pub x_unit: String,
    pub y_unit: String,
    pub default_x: (f64, f64),
    pub default_y: (f64, f64),
    pub default_cursor_x: f64,
    pub curves: Vec<ModelCurve>,
    pub scatter: Vec<[f64; 2]>,
    pub scatter_label: String,
    pub zone: Option<HighlightZone>,
    pub top_right_note: Option<String>,
    pub summary_footer: String,
    pub friction: Option<FrictionModelParams>,
}

impl CalibrationChart {
    pub fn refresh_friction_curves(&mut self, smooth_zero: bool) {
        let Some(params) = self.friction.clone() else {
            return;
        };
        let w_max = params.max_speed_rad_s.max(1.0);
        let n = 480usize;
        let mut total_pts = Vec::with_capacity(n + 1);
        let mut coulomb_pts = Vec::with_capacity(n + 1);
        let mut viscous_pts = Vec::with_capacity(n + 1);
        let mut stribeck_pts = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let frac = (i as f64 / n as f64) * 2.0 - 1.0;
            // Cluster extra points near zero so sharp zero-crossings look razor crisp
            let w = if frac.abs() < 0.15 {
                (frac / 0.15) * (w_max * 0.06)
            } else {
                frac.signum()
                    * (w_max * 0.06 + ((frac.abs() - 0.15) / 0.85) * (w_max * 0.94))
            };
            let (tot, coul, visc, strib) = params.evaluate(w, smooth_zero);
            total_pts.push([w, tot]);
            coulomb_pts.push([w, coul]);
            viscous_pts.push([w, visc]);
            stribeck_pts.push([w, strib]);
        }
        if self.curves.len() == 4 {
            self.curves[0].points = total_pts;
            self.curves[1].points = coulomb_pts;
            self.curves[2].points = viscous_pts;
            self.curves[3].points = stribeck_pts;
        }
        let (peak_w, peak_y) = params.low_speed_peak(smooth_zero);
        let zone_end = (params.stribeck_rad_s * 2.2)
            .max(params.transition_rad_s * 3.0)
            .clamp(w_max * 0.12, w_max * 0.42);
        self.zone = (peak_y.abs() > 1e-4).then(|| HighlightZone {
            x_range: (0.0, zone_end),
            y_range: Some((0.0, self.default_y.1)),
            label: format!("低速峰值 ≈ {peak_y:.3} A"),
            label_at: (peak_w.max(zone_end * 0.12), peak_y),
        });
    }

    pub fn formula_readout(&self, x: f64, smooth_zero: bool) -> String {
        if let Some(params) = &self.friction {
            let (tot, coul, visc, strib) = params.evaluate(x, smooth_zero);
            return format!(
                "ω = {x:+.3} rad/s  |  总 = {tot:+.4} A = 库仑({coul:+.4}) + Stribeck({strib:+.4}) + 粘滞({visc:+.4}) A"
            );
        }
        let mut parts = Vec::new();
        for curve in &self.curves {
            if let Some(y) = interpolate_y(&curve.points, x) {
                parts.push(format!("{}({y:+.4})", curve.short_name));
            }
        }
        if parts.is_empty() {
            format!("{} = {x:+.4} {}", self.x_symbol, self.x_unit)
        } else {
            format!(
                "{} = {x:+.4} {}  |  {} {}",
                self.x_symbol,
                self.x_unit,
                parts.join("  ·  "),
                self.y_unit
            )
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct CalibrationPageState {
    pub kind: CalibrationScopeKind,
    pub start_time: f64,
    pub end_time: Option<f64>,
    pub show_characteristic: bool,
    pub smooth_zero: bool,
    pub show_points: bool,
    pub hidden_curves: HashSet<usize>,
    pub axes: PlotAxes,
    pub hover_x: Option<f64>,
    pub badge: CalibrationReviewBadge,
    pub chart: Option<CalibrationChart>,
}

impl CalibrationPageState {
    pub fn new(kind: CalibrationScopeKind, start_time: f64) -> Self {
        Self {
            kind,
            start_time,
            end_time: None,
            show_characteristic: false,
            smooth_zero: true,
            show_points: true,
            hidden_curves: HashSet::new(),
            axes: PlotAxes::default(),
            hover_x: None,
            badge: CalibrationReviewBadge::Running,
            chart: None,
        }
    }

    pub fn attach_chart(&mut self, mut chart: CalibrationChart) {
        if chart.friction.is_some() {
            chart.refresh_friction_curves(self.smooth_zero);
        }
        self.axes = PlotAxes {
            x: chart.default_x,
            y: chart.default_y,
            manual_x: true,
            manual_y: true,
            fit_y: false,
        };
        self.hover_x = None;
        self.hidden_curves.clear();
        self.show_characteristic = true;
        self.badge = CalibrationReviewBadge::Pending;
        self.chart = Some(chart);
    }

    pub fn reset_zoom(&mut self) {
        if let Some(chart) = &self.chart {
            self.axes.x = chart.default_x;
            self.axes.y = chart.default_y;
        }
    }
}

fn param_value(params: &ParameterSnapshot, id: u32) -> Option<f64> {
    params
        .entries
        .iter()
        .find(|entry| entry.key.id == id)
        .map(|entry| entry.value.number())
        .filter(|v| v.is_finite())
}

fn param_saved(params: &ParameterSnapshot, id: u32) -> Option<f64> {
    params
        .entries
        .iter()
        .find(|entry| entry.key.id == id)
        .map(|entry| entry.saved.number())
        .filter(|v| v.is_finite())
}

fn wrap_pi(angle: f64) -> f64 {
    (angle + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

fn interpolate_y(points: &[[f64; 2]], x: f64) -> Option<f64> {
    if points.is_empty() {
        return None;
    }
    if points.len() == 1 {
        return points[0][1].is_finite().then_some(points[0][1]);
    }
    let idx = points.partition_point(|p| p[0] < x);
    if idx == 0 {
        return points[0][1].is_finite().then_some(points[0][1]);
    }
    if idx >= points.len() {
        let last = points[points.len() - 1][1];
        return last.is_finite().then_some(last);
    }
    let a = points[idx - 1];
    let b = points[idx];
    if !a[1].is_finite() || !b[1].is_finite() {
        return None;
    }
    // Avoid interpolating across a wrap-around discontinuity (e.g. sawtooth +pi -> -pi)
    if (b[1] - a[1]).abs() > 4.2 {
        return Some(if (x - a[0]).abs() < (b[0] - x).abs() {
            a[1]
        } else {
            b[1]
        });
    }
    let span = b[0] - a[0];
    if span.abs() < 1e-12 {
        return Some(b[1]);
    }
    let t = ((x - a[0]) / span).clamp(0.0, 1.0);
    Some(a[1] + (b[1] - a[1]) * t)
}

fn window_samples<'a>(
    samples: &'a VecDeque<Sample>,
    start_time: f64,
    end_time: Option<f64>,
) -> Vec<&'a Sample> {
    let end = end_time.unwrap_or(f64::INFINITY);
    samples
        .iter()
        .filter(|s| s.time.is_finite() && s.time >= start_time - 0.05 && s.time <= end + 0.05)
        .collect()
}

pub(crate) fn build_calibration_chart(
    kind: CalibrationScopeKind,
    snapshot: &RuntimeSnapshot,
    samples: &VecDeque<Sample>,
    start_time: f64,
    end_time: Option<f64>,
    motor_geometry: (f64, f64),
) -> CalibrationChart {
    let captured = window_samples(samples, start_time, end_time);
    match kind {
        CalibrationScopeKind::Commission(CommissioningAction::Friction) => {
            build_friction_chart(&snapshot.parameters, &captured)
        }
        CalibrationScopeKind::Commission(CommissioningAction::TorqueRipple) => {
            build_torque_ripple_chart(&snapshot.parameters, &captured)
        }
        CalibrationScopeKind::Commission(CommissioningAction::LoadTorqueZero) => {
            build_torque_zero_chart(&snapshot.parameters, &captured)
        }
        CalibrationScopeKind::Commission(
            CommissioningAction::ElectricalZero | CommissioningAction::OriginalEncoder,
        ) => build_electrical_zero_chart(
            kind,
            snapshot.calibration_backup.as_ref(),
            &captured,
            motor_geometry,
        ),
        CalibrationScopeKind::Commission(
            CommissioningAction::Gongwang
            | CommissioningAction::EncoderMotor
            | CommissioningAction::EncoderOutput
            | CommissioningAction::Jingang,
        ) => build_encoder_linearity_chart(kind, &captured, motor_geometry),
        CalibrationScopeKind::Commission(CommissioningAction::OutputZero) => {
            build_output_zero_chart(&snapshot.parameters, &snapshot.telemetry, &captured)
        }
        CalibrationScopeKind::Gravity => build_gravity_chart(
            &snapshot.gravity,
            snapshot.control_modes.effort_unit(),
        ),
    }
}

fn build_friction_chart(params: &ParameterSnapshot, captured: &[&Sample]) -> CalibrationChart {
    let coulomb_a = param_value(params, 0x6202).unwrap_or(0.0).max(0.0);
    let viscous_a_s = param_value(params, 0x6203).unwrap_or(0.0).max(0.0);
    let transition_rad_s = param_value(params, 0x6204).unwrap_or(0.05).max(1e-3);
    let static_pos_a = param_value(params, 0x6207).unwrap_or(coulomb_a).max(coulomb_a);
    let static_neg_a = param_value(params, 0x6208).unwrap_or(coulomb_a).max(coulomb_a);
    let stribeck_rad_s = param_value(params, 0x6209).unwrap_or(0.0).max(0.0);
    let id_speed = param_value(params, 0x5022).unwrap_or(6.0).abs().max(1.0);

    // Extract steady-state plateau scatter points (omega_rad_s, iq_a) from captured telemetry
    let mut scatter = extract_friction_plateaus(captured);
    let max_measured_w = scatter
        .iter()
        .map(|p| p[0].abs())
        .fold(0.0_f64, f64::max);
    let max_speed_rad_s = id_speed.max(max_measured_w * 1.08).clamp(1.0, 60.0);
    scatter.retain(|p| p[0].abs() <= max_speed_rad_s * 1.15);

    let model = FrictionModelParams {
        coulomb_a,
        viscous_a_s,
        transition_rad_s,
        static_pos_a,
        static_neg_a,
        stribeck_rad_s,
        max_speed_rad_s,
    };

    let edge_pos = model.evaluate(max_speed_rad_s, true).0.abs();
    let edge_neg = model.evaluate(-max_speed_rad_s, true).0.abs();
    let peak_pos = model.low_speed_peak(true).1.abs();
    let max_scatter_y = scatter
        .iter()
        .map(|p| p[1].abs())
        .fold(0.0_f64, f64::max);
    let y_bound = edge_pos
        .max(edge_neg)
        .max(peak_pos)
        .max(static_pos_a)
        .max(static_neg_a)
        .max(max_scatter_y)
        .max(0.2)
        * 1.32;

    let (peak_w, _) = model.low_speed_peak(true);
    let mut chart = CalibrationChart {
        title: "摩擦辨识特性曲线 · Stribeck + 库仑 + 粘滞分解".into(),
        subtitle: "出轴空载实测 q 轴电流拟合模型".into(),
        x_label: "转速 ω (rad/s)".into(),
        y_label: "电流 (A)".into(),
        x_symbol: "ω".into(),
        x_unit: "rad/s".into(),
        y_unit: "A".into(),
        default_x: (-max_speed_rad_s, max_speed_rad_s),
        default_y: (-y_bound, y_bound),
        default_cursor_x: peak_w.max(max_speed_rad_s * 0.16),
        curves: vec![
            ModelCurve {
                label: "总摩擦电流 Iq(ω)".into(),
                short_name: "总".into(),
                color: SeriesColor::Blue,
                pattern: LinePattern::Solid,
                width: 2.5,
                points: Vec::new(),
            },
            ModelCurve {
                label: "① 库仑摩擦 Ic·sgn(ω)".into(),
                short_name: "库仑".into(),
                color: SeriesColor::Green,
                pattern: LinePattern::Dashed,
                width: 1.7,
                points: Vec::new(),
            },
            ModelCurve {
                label: "② 粘滞摩擦 B·ω".into(),
                short_name: "粘滞".into(),
                color: SeriesColor::Amber,
                pattern: LinePattern::Dashed,
                width: 1.7,
                points: Vec::new(),
            },
            ModelCurve {
                label: "③ Stribeck 静摩擦增量".into(),
                short_name: "Stribeck".into(),
                color: SeriesColor::Purple,
                pattern: LinePattern::Dotted,
                width: 1.8,
                points: Vec::new(),
            },
        ],
        scatter,
        scatter_label: "实测稳态点".into(),
        zone: None,
        top_right_note: Some("中高速: 库仑 + 粘滞 B·ω 主导 (线性爬升)".into()),
        summary_footer: format!(
            "Ic={coulomb_a:.3} A   Is+={static_pos_a:.3} A   Is-={static_neg_a:.3} A   ωs={stribeck_rad_s:.3} rad/s   B={viscous_a_s:.4} A·s/rad"
        ),
        friction: Some(model),
    };
    chart.refresh_friction_curves(true);
    chart
}

fn extract_friction_plateaus(captured: &[&Sample]) -> Vec<[f64; 2]> {
    if captured.len() < 12 {
        return Vec::new();
    }
    let rpm_to_rad = std::f64::consts::TAU / 60.0;
    // Group samples where target speed (or actual speed) holds steady
    let mut segments: Vec<(f64, Vec<(f64, f64)>)> = Vec::new();
    for s in captured {
        let w = s.speed_rpm * rpm_to_rad;
        let iq = s.iq_a;
        if !w.is_finite() || !iq.is_finite() || w.abs() < 0.03 {
            continue;
        }
        let cmd_w = s
            .command_speed_rpm
            .filter(|v| v.is_finite() && v.abs() > 0.2)
            .map(|v| v * rpm_to_rad)
            .unwrap_or(w);
        if (w - cmd_w).abs() > cmd_w.abs().max(0.4) * 0.30 {
            continue;
        }
        if let Some((ref_w, pts)) = segments.last_mut()
            && (*ref_w - cmd_w).abs() <= cmd_w.abs().max(0.25) * 0.08
        {
            pts.push((w, iq));
            continue;
        }
        segments.push((cmd_w, vec![(w, iq)]));
    }
    let mut points = Vec::new();
    for (_, pts) in segments {
        if pts.len() < 5 {
            continue;
        }
        // Take the settled second half of each plateau
        let settled = &pts[pts.len() / 2..];
        if settled.is_empty() {
            continue;
        }
        let n = settled.len() as f64;
        let mean_w = settled.iter().map(|p| p.0).sum::<f64>() / n;
        let mean_iq = settled.iter().map(|p| p.1).sum::<f64>() / n;
        if mean_w.is_finite() && mean_iq.is_finite() {
            // Merge plateaus with nearly identical mean speed
            if let Some(existing) = points.iter_mut().find(|p: &&mut [f64; 2]| {
                (p[0] - mean_w).abs() < mean_w.abs().max(0.2) * 0.06 && p[0].signum() == mean_w.signum()
            }) {
                existing[0] = 0.5 * (existing[0] + mean_w);
                existing[1] = 0.5 * (existing[1] + mean_iq);
            } else {
                points.push([mean_w, mean_iq]);
            }
        }
    }
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    points
}

fn build_torque_ripple_chart(params: &ParameterSnapshot, captured: &[&Sample]) -> CalibrationChart {
    let orders = [1.0_f64, 2.0, 4.0, 8.0];
    let mut cos_c = [0.0_f64; 4];
    let mut sin_c = [0.0_f64; 4];
    for i in 0..4 {
        cos_c[i] = param_value(params, 0x6504 + (i as u32) * 2).unwrap_or(0.0);
        sin_c[i] = param_value(params, 0x6505 + (i as u32) * 2).unwrap_or(0.0);
    }
    let delay_us = param_value(params, 0x6503).unwrap_or(0.0);

    let n = 360usize;
    let mut total_pts = Vec::with_capacity(n + 1);
    let mut h_pts: [Vec<[f64; 2]>; 4] = Default::default();
    let mut max_y = 0.05_f64;
    let mut min_tot = f64::INFINITY;
    let mut max_tot = f64::NEG_INFINITY;
    let mut peak_theta = 0.0_f64;
    for k in 0..=n {
        let theta = -std::f64::consts::PI + std::f64::consts::TAU * (k as f64 / n as f64);
        let mut tot = 0.0;
        for i in 0..4 {
            let v = cos_c[i] * (orders[i] * theta).cos() + sin_c[i] * (orders[i] * theta).sin();
            h_pts[i].push([theta, v]);
            tot += v;
            max_y = max_y.max(v.abs());
        }
        if tot > max_tot {
            max_tot = tot;
            peak_theta = theta;
        }
        min_tot = min_tot.min(tot);
        max_y = max_y.max(tot.abs());
        total_pts.push([theta, tot]);
    }

    // Bin captured (electrical_angle_rad, load_torque_nm - mean) into 36 phase bins
    let mut scatter = Vec::new();
    let valid_pairs: Vec<(f64, f64)> = captured
        .iter()
        .filter_map(|s| {
            let th = s.electrical_angle_rad.filter(|v| v.is_finite())?;
            let tq = s.load_torque_nm.filter(|v| v.is_finite())?;
            Some((wrap_pi(th), tq))
        })
        .collect();
    if valid_pairs.len() >= 18 {
        let mean_tq = valid_pairs.iter().map(|p| p.1).sum::<f64>() / valid_pairs.len() as f64;
        let mut bins = [(0.0_f64, 0.0_f64, 0usize); 36];
        for (th, tq) in valid_pairs {
            let idx = (((th + std::f64::consts::PI) / std::f64::consts::TAU) * 36.0)
                .floor()
                .clamp(0.0, 35.0) as usize;
            bins[idx].0 += th;
            bins[idx].1 += tq - mean_tq;
            bins[idx].2 += 1;
        }
        for (sum_th, sum_tq, cnt) in bins {
            if cnt > 0 {
                let y = sum_tq / cnt as f64;
                max_y = max_y.max(y.abs());
                scatter.push([sum_th / cnt as f64, y]);
            }
        }
    }

    let p2p = (max_tot - min_tot).max(0.0);
    let amps = [0, 1, 2, 3].map(|i| cos_c[i].hypot(sin_c[i]));
    let y_bound = (max_y * 1.35).max(0.05);

    CalibrationChart {
        title: "负载力矩倍频辨识特性 · 谐波脉动分解".into(),
        subtitle: "电角度单周期 1x / 2x / 4x / 8x 谐波分量".into(),
        x_label: "电角度 θe (rad)".into(),
        y_label: "脉动力矩 (N·m)".into(),
        x_symbol: "θe".into(),
        x_unit: "rad".into(),
        y_unit: "N·m".into(),
        default_x: (-std::f64::consts::PI, std::f64::consts::PI),
        default_y: (-y_bound, y_bound),
        default_cursor_x: peak_theta,
        curves: vec![
            ModelCurve {
                label: "总谐波脉动 Δτ(θe)".into(),
                short_name: "总脉动".into(),
                color: SeriesColor::Blue,
                pattern: LinePattern::Solid,
                width: 2.5,
                points: total_pts,
            },
            ModelCurve {
                label: "① 1x 电基波".into(),
                short_name: "1x".into(),
                color: SeriesColor::Green,
                pattern: LinePattern::Dashed,
                width: 1.6,
                points: h_pts[0].clone(),
            },
            ModelCurve {
                label: "② 2x 二倍频".into(),
                short_name: "2x".into(),
                color: SeriesColor::Amber,
                pattern: LinePattern::Dashed,
                width: 1.6,
                points: h_pts[1].clone(),
            },
            ModelCurve {
                label: "③ 4x 四倍频".into(),
                short_name: "4x".into(),
                color: SeriesColor::Purple,
                pattern: LinePattern::Dotted,
                width: 1.7,
                points: h_pts[2].clone(),
            },
            ModelCurve {
                label: "④ 8x 八倍频".into(),
                short_name: "8x".into(),
                color: SeriesColor::Cyan,
                pattern: LinePattern::Dotted,
                width: 1.7,
                points: h_pts[3].clone(),
            },
        ],
        scatter,
        scatter_label: "分箱实测脉动".into(),
        zone: (p2p > 1e-4).then(|| HighlightZone {
            x_range: (peak_theta - 0.25, peak_theta + 0.25),
            y_range: Some((-y_bound, y_bound)),
            label: format!("峰峰值 ≈ {p2p:.4} N·m"),
            label_at: (peak_theta, max_tot),
        }),
        top_right_note: Some("电角度周期 [-π, +π] 谐波重构".into()),
        summary_footer: format!(
            "A1={:.4}   A2={:.4}   A4={:.4}   A8={:.4} N·m   延迟={delay_us:.0} μs",
            amps[0], amps[1], amps[2], amps[3]
        ),
        friction: None,
    }
}

fn build_torque_zero_chart(params: &ParameterSnapshot, captured: &[&Sample]) -> CalibrationChart {
    let zero_nm = param_value(params, 0x6102).unwrap_or(0.0);
    let prev_zero_nm = param_saved(params, 0x6102).unwrap_or(0.0);
    let delta_zero = zero_nm - prev_zero_nm;

    let t0 = captured.first().map_or(0.0, |s| s.time);
    let mut raw_curve = Vec::new();
    let mut comp_curve = Vec::new();
    let mut scatter = Vec::new();
    let step = (captured.len() / 240).max(1);
    let scatter_step = (captured.len() / 28).max(1);
    let mut max_y = zero_nm.abs().max(prev_zero_nm.abs()).max(0.05);

    for (idx, s) in captured.iter().enumerate() {
        let Some(tq) = s.load_torque_nm.filter(|v| v.is_finite()) else {
            continue;
        };
        let dt = (s.time - t0).max(0.0);
        // During calibration `tq` was measured with previous zero; post-zero shifted by `-delta_zero`
        let corrected = tq - delta_zero;
        max_y = max_y.max(tq.abs()).max(corrected.abs());
        if idx % step == 0 {
            raw_curve.push([dt, tq]);
            comp_curve.push([dt, corrected]);
        }
        if idx % scatter_step == 0 {
            scatter.push([dt, corrected]);
        }
    }

    let x_end = raw_curve.last().map_or(1.0, |p| p[0]).max(1.0);
    if raw_curve.is_empty() {
        raw_curve = vec![[0.0, zero_nm], [1.0, zero_nm]];
        comp_curve = vec![[0.0, 0.0], [1.0, 0.0]];
    }
    let bias_line = vec![[0.0, zero_nm], [x_end, zero_nm]];
    let y_bound = (max_y * 1.35).max(0.1);

    CalibrationChart {
        title: "力矩传感器标零对比曲线".into(),
        subtitle: "正反空载标零前后零点偏移对比".into(),
        x_label: "采样时间 t (s)".into(),
        y_label: "负载力矩 (N·m)".into(),
        x_symbol: "t".into(),
        x_unit: "s".into(),
        y_unit: "N·m".into(),
        default_x: (0.0, x_end),
        default_y: (-y_bound, y_bound),
        default_cursor_x: x_end * 0.5,
        curves: vec![
            ModelCurve {
                label: "标零后净力矩 τ_net".into(),
                short_name: "标零后".into(),
                color: SeriesColor::Blue,
                pattern: LinePattern::Solid,
                width: 2.3,
                points: comp_curve,
            },
            ModelCurve {
                label: "① 标零前原始读数".into(),
                short_name: "标零前".into(),
                color: SeriesColor::Amber,
                pattern: LinePattern::Dashed,
                width: 1.6,
                points: raw_curve,
            },
            ModelCurve {
                label: "② 辨识零位偏置 τ0".into(),
                short_name: "零偏".into(),
                color: SeriesColor::Green,
                pattern: LinePattern::Dashed,
                width: 1.6,
                points: bias_line,
            },
        ],
        scatter,
        scatter_label: "标零后采样点".into(),
        zone: None,
        top_right_note: Some(format!("零位更新 Δτ0 = {delta_zero:+.4} N·m")),
        summary_footer: format!(
            "当前零位 τ0 = {zero_nm:+.4} N·m   原保存零位 = {prev_zero_nm:+.4} N·m   修正量 = {delta_zero:+.4} N·m"
        ),
        friction: None,
    }
}

fn build_electrical_zero_chart(
    kind: CalibrationScopeKind,
    backup: Option<&CalibrationBackup>,
    captured: &[&Sample],
    motor_geometry: (f64, f64),
) -> CalibrationChart {
    let (offset_rad, dir, pole_pairs) = if let Some(b) = backup {
        (
            f64::from(b.values[0]),
            if b.values[1] != 0.0 {
                f64::from(b.values[1])
            } else {
                1.0
            },
            f64::from(b.values[4]).max(1.0),
        )
    } else {
        (0.0, 1.0, motor_geometry.0.max(1.0))
    };

    // Plot 2 electrical periods around mechanical zero: [-2*pi/p, +2*pi/p]
    let mech_span = std::f64::consts::TAU / pole_pairs;
    let n = 360usize;
    let mut aligned_pts = Vec::with_capacity(n + 1);
    let mut unaligned_pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let th_m = -mech_span + 2.0 * mech_span * (i as f64 / n as f64);
        let th_e = wrap_pi(dir * pole_pairs * th_m - offset_rad);
        let th_raw = wrap_pi(dir * pole_pairs * th_m);
        aligned_pts.push([th_m, th_e]);
        unaligned_pts.push([th_m, th_raw]);
    }
    let lock_mech = wrap_pi(offset_rad) / (dir * pole_pairs);

    // Scatter measured (wrapped mechanical angle in [-mech_span, mech_span], electrical_angle)
    let mut scatter = Vec::new();
    let step = (captured.len() / 42).max(1);
    for (idx, s) in captured.iter().enumerate() {
        if idx % step != 0 || !s.motor_position_rad.is_finite() {
            continue;
        }
        let period = 2.0 * mech_span;
        let th_m = (s.motor_position_rad + mech_span).rem_euclid(period) - mech_span;
        let th_e = wrap_pi(dir * pole_pairs * th_m - offset_rad);
        scatter.push([th_m, th_e]);
    }

    let y_bound = std::f64::consts::PI * 1.18;
    CalibrationChart {
        title: format!("{}特性曲线 · 电角度锁相零位映射", kind.title()),
        subtitle: "机械角 θm -> 电角度 θe 相位对齐关系".into(),
        x_label: "电机机械角 θm (rad)".into(),
        y_label: "电角度 θe (rad)".into(),
        x_symbol: "θm".into(),
        x_unit: "rad".into(),
        y_unit: "rad".into(),
        default_x: (-mech_span, mech_span),
        default_y: (-y_bound, y_bound),
        default_cursor_x: lock_mech,
        curves: vec![
            ModelCurve {
                label: "校准后电角度 θe(θm)".into(),
                short_name: "电角度".into(),
                color: SeriesColor::Blue,
                pattern: LinePattern::Solid,
                width: 2.4,
                points: aligned_pts,
            },
            ModelCurve {
                label: "① 零偏置前参考 dir·p·θm".into(),
                short_name: "未偏置".into(),
                color: SeriesColor::Amber,
                pattern: LinePattern::Dashed,
                width: 1.5,
                points: unaligned_pts,
            },
        ],
        scatter,
        scatter_label: "实测轨迹点".into(),
        zone: Some(HighlightZone {
            x_range: (lock_mech - mech_span * 0.06, lock_mech + mech_span * 0.06),
            y_range: Some((-y_bound, y_bound)),
            label: format!(
                "电角度零偏 θ0 = {offset_rad:+.4} rad ({:+.1}°)",
                offset_rad.to_degrees()
            ),
            label_at: (lock_mech, 0.45),
        }),
        top_right_note: Some(format!("极对数 p = {pole_pairs:.0} · 编码器方向 = {dir:+.0}")),
        summary_footer: format!(
            "θ_offset = {offset_rad:+.5} rad ({:+.2}°)   编码器方向 = {dir:+.0}   极对数 p = {pole_pairs:.0}",
            offset_rad.to_degrees()
        ),
        friction: None,
    }
}

fn build_encoder_linearity_chart(
    kind: CalibrationScopeKind,
    captured: &[&Sample],
    motor_geometry: (f64, f64),
) -> CalibrationChart {
    let use_output = matches!(
        kind,
        CalibrationScopeKind::Commission(CommissioningAction::EncoderOutput)
    );
    let rpm_to_rad = std::f64::consts::TAU / 60.0;
    // Bin steady rotation samples across [-pi, +pi] mechanical angle
    let mut bins = [(0.0_f64, 0.0_f64, 0.0_f64, 0usize); 72];
    let mut speeds = Vec::new();
    let mut currents = Vec::new();
    for s in captured {
        let pos = if use_output {
            s.position_rad.unwrap_or(s.output_position_rad)
        } else if s.motor_position_rad.is_finite() {
            s.motor_position_rad
        } else {
            s.output_position_rad * motor_geometry.1.max(1.0)
        };
        let w = s.speed_rpm * rpm_to_rad;
        if !pos.is_finite() || !w.is_finite() || !s.iq_a.is_finite() || w.abs() < 0.05 {
            continue;
        }
        speeds.push(w.abs());
        currents.push(s.iq_a.abs());
        let th = wrap_pi(pos);
        let idx = (((th + std::f64::consts::PI) / std::f64::consts::TAU) * 72.0)
            .floor()
            .clamp(0.0, 71.0) as usize;
        bins[idx].0 += th;
        bins[idx].1 += w.abs();
        bins[idx].2 += s.iq_a.abs();
        bins[idx].3 += 1;
    }

    let mean_w = if speeds.is_empty() {
        0.0
    } else {
        speeds.iter().sum::<f64>() / speeds.len() as f64
    };
    let mean_iq = if currents.is_empty() {
        0.0
    } else {
        currents.iter().sum::<f64>() / currents.len() as f64
    };

    let mut vel_ripple = Vec::new();
    let mut iq_ripple = Vec::new();
    let mut scatter = Vec::new();
    let mut max_y = 0.05_f64;
    for (i, (sum_th, sum_w, sum_iq, cnt)) in bins.into_iter().enumerate() {
        if cnt > 0 {
            let th = sum_th / cnt as f64;
            let dw = sum_w / cnt as f64 - mean_w;
            let diq = sum_iq / cnt as f64 - mean_iq;
            max_y = max_y.max(dw.abs()).max(diq.abs());
            vel_ripple.push([th, dw]);
            iq_ripple.push([th, diq]);
            if i % 2 == 0 {
                scatter.push([th, dw]);
            }
        }
    }
    if vel_ripple.is_empty() {
        vel_ripple = vec![[-std::f64::consts::PI, 0.0], [std::f64::consts::PI, 0.0]];
        iq_ripple = vec![[-std::f64::consts::PI, 0.0], [std::f64::consts::PI, 0.0]];
    }
    let y_bound = (max_y * 1.4).max(0.05);
    let axis_name = if use_output { "输出轴角 θ (rad)" } else { "电机机械角 θm (rad)" };

    CalibrationChart {
        title: format!("{}单圈角度平滑度与波动曲线", kind.title()),
        subtitle: "单圈机械角 [-π, +π] 转速与电流波动分布".into(),
        x_label: axis_name.into(),
        y_label: "单圈波动量".into(),
        x_symbol: "θ".into(),
        x_unit: "rad".into(),
        y_unit: "rad/s | A".into(),
        default_x: (-std::f64::consts::PI, std::f64::consts::PI),
        default_y: (-y_bound, y_bound),
        default_cursor_x: 0.0,
        curves: vec![
            ModelCurve {
                label: "单圈转速波动 Δω(θ) [rad/s]".into(),
                short_name: "Δω".into(),
                color: SeriesColor::Blue,
                pattern: LinePattern::Solid,
                width: 2.3,
                points: vel_ripple,
            },
            ModelCurve {
                label: "① 单圈电流波动 ΔIq(θ) [A]".into(),
                short_name: "ΔIq".into(),
                color: SeriesColor::Green,
                pattern: LinePattern::Dashed,
                width: 1.6,
                points: iq_ripple,
            },
            ModelCurve {
                label: "② 理想零波动基线".into(),
                short_name: "基线".into(),
                color: SeriesColor::Amber,
                pattern: LinePattern::Dotted,
                width: 1.4,
                points: vec![[-std::f64::consts::PI, 0.0], [std::f64::consts::PI, 0.0]],
            },
        ],
        scatter,
        scatter_label: "分箱实测点".into(),
        zone: None,
        top_right_note: Some("标定表已装载至编码器非线性补偿器".into()),
        summary_footer: format!(
            "标定平均转速 |ω| = {mean_w:.3} rad/s   平均电流 |Iq| = {mean_iq:.3} A   有效分箱 = {} / 72",
            bins.iter().filter(|b| b.3 > 0).count()
        ),
        friction: None,
    }
}

fn build_output_zero_chart(
    params: &ParameterSnapshot,
    latest: &Sample,
    captured: &[&Sample],
) -> CalibrationChart {
    let offset_rad = param_value(params, 0x5101)
        .or_else(|| param_value(params, 0x5102))
        .unwrap_or(0.0);
    let saved_rad = param_saved(params, 0x5101)
        .or_else(|| param_saved(params, 0x5102))
        .unwrap_or(0.0);
    let current_pos = latest
        .position_rad
        .unwrap_or(latest.output_position_rad);
    let current_pos = if current_pos.is_finite() {
        current_pos
    } else {
        0.0
    };
    let span = std::f64::consts::PI;
    let raw_center = offset_rad;
    let x_min = raw_center - span;
    let x_max = raw_center + span;
    let after_line = vec![[x_min, x_min - offset_rad], [x_max, x_max - offset_rad]];
    let before_line = vec![[x_min, x_min - saved_rad], [x_max, x_max - saved_rad]];
    let mut scatter = vec![[offset_rad + current_pos, current_pos]];
    if let Some(first) = captured.first().and_then(|s| s.position_rad)
        && first.is_finite()
    {
        scatter.push([saved_rad + first, first]);
    }
    let y_bound = (span + (offset_rad - saved_rad).abs()).max(1.0) * 1.15;

    CalibrationChart {
        title: "输出轴编码器标零坐标变换曲线".into(),
        subtitle: "标零前后输出轴机械角零点映射".into(),
        x_label: "编码器原始角 θ_raw (rad)".into(),
        y_label: "输出轴位置 θ_out (rad)".into(),
        x_symbol: "θ_raw".into(),
        x_unit: "rad".into(),
        y_unit: "rad".into(),
        default_x: (x_min, x_max),
        default_y: (-y_bound, y_bound),
        default_cursor_x: offset_rad,
        curves: vec![
            ModelCurve {
                label: "标零后输出位置 θ_out".into(),
                short_name: "标零后".into(),
                color: SeriesColor::Blue,
                pattern: LinePattern::Solid,
                width: 2.4,
                points: after_line,
            },
            ModelCurve {
                label: "① 标零前输出位置".into(),
                short_name: "标零前".into(),
                color: SeriesColor::Amber,
                pattern: LinePattern::Dashed,
                width: 1.6,
                points: before_line,
            },
        ],
        scatter,
        scatter_label: "当前轴位置".into(),
        zone: Some(HighlightZone {
            x_range: (offset_rad - 0.12, offset_rad + 0.12),
            y_range: Some((-y_bound, y_bound)),
            label: format!("新零点 θ0 = {offset_rad:+.4} rad ({:+.1}°)", offset_rad.to_degrees()),
            label_at: (offset_rad, 0.35),
        }),
        top_right_note: None,
        summary_footer: format!(
            "新零位偏置 = {offset_rad:+.4} rad ({:+.2}°)   原保存零位 = {saved_rad:+.4} rad   当前位置 = {current_pos:+.4} rad",
            offset_rad.to_degrees()
        ),
        friction: None,
    }
}

fn build_gravity_chart(status: &GravityStatus, effort_unit: &str) -> CalibrationChart {
    let model = status.pending_model.or(status.model).unwrap_or_default();
    let holds = &status.holds[..status.hold_count.min(status.holds.len())];

    let mut min_th = -std::f64::consts::PI;
    let mut max_th = std::f64::consts::PI;
    if !holds.is_empty() {
        let lo = holds.iter().map(|h| h[0]).fold(f64::INFINITY, f64::min);
        let hi = holds.iter().map(|h| h[0]).fold(f64::NEG_INFINITY, f64::max);
        let pad = ((hi - lo) * 0.45).max(0.6);
        min_th = (lo - pad).min(-std::f64::consts::FRAC_PI_2);
        max_th = (hi + pad).max(std::f64::consts::FRAC_PI_2);
    }

    let n = 320usize;
    let mut total_pts = Vec::with_capacity(n + 1);
    let mut sin_pts = Vec::with_capacity(n + 1);
    let mut cos_pts = Vec::with_capacity(n + 1);
    let mut bias_pts = Vec::with_capacity(n + 1);
    let mut max_y = model.amplitude().max(0.1);
    for i in 0..=n {
        let th = min_th + (max_th - min_th) * (i as f64 / n as f64);
        let s = model.sin_coeff * th.sin();
        let c = model.cos_coeff * th.cos();
        let tot = s + c + model.bias;
        max_y = max_y.max(tot.abs()).max(s.abs()).max(c.abs());
        total_pts.push([th, tot]);
        sin_pts.push([th, s]);
        cos_pts.push([th, c]);
        bias_pts.push([th, model.bias]);
    }

    let mut scatter = Vec::with_capacity(holds.len());
    for h in holds {
        if h[0].is_finite() && h[1].is_finite() {
            max_y = max_y.max(h[1].abs());
            scatter.push([h[0], h[1]]);
        }
    }

    let zero_rad = model.zero_angle_rad();
    let y_bound = (max_y * 1.32).max(0.2);

    CalibrationChart {
        title: "单摆重力辨识特性曲线 · 正余弦重力矩分解".into(),
        subtitle: "多驻留点往返采样拟合 τ_g(θ) = A·sin(θ) + B·cos(θ)".into(),
        x_label: "输出轴位置 θ (rad)".into(),
        y_label: format!("重力项 ({effort_unit})"),
        x_symbol: "θ".into(),
        x_unit: "rad".into(),
        y_unit: effort_unit.into(),
        default_x: (min_th, max_th),
        default_y: (-y_bound, y_bound),
        default_cursor_x: status.reference_rad.unwrap_or(zero_rad),
        curves: vec![
            ModelCurve {
                label: format!("总重力模型 τ(θ) [{effort_unit}]"),
                short_name: "总重力".into(),
                color: SeriesColor::Blue,
                pattern: LinePattern::Solid,
                width: 2.5,
                points: total_pts,
            },
            ModelCurve {
                label: "① A·sin(θ) 分量".into(),
                short_name: "sin项".into(),
                color: SeriesColor::Green,
                pattern: LinePattern::Dashed,
                width: 1.7,
                points: sin_pts,
            },
            ModelCurve {
                label: "② B·cos(θ) 分量".into(),
                short_name: "cos项".into(),
                color: SeriesColor::Amber,
                pattern: LinePattern::Dashed,
                width: 1.7,
                points: cos_pts,
            },
            ModelCurve {
                label: "③ 静偏置项 bias".into(),
                short_name: "偏置".into(),
                color: SeriesColor::Purple,
                pattern: LinePattern::Dotted,
                width: 1.6,
                points: bias_pts,
            },
        ],
        scatter,
        scatter_label: "驻留实测点".into(),
        zone: (zero_rad >= min_th && zero_rad <= max_th).then(|| HighlightZone {
            x_range: (zero_rad - 0.08, zero_rad + 0.08),
            y_range: Some((-y_bound, y_bound)),
            label: format!("下垂零位 ≈ {:+.1}°", zero_rad.to_degrees()),
            label_at: (zero_rad, y_bound * 0.65),
        }),
        top_right_note: Some(format!("重力幅值 G = {:.3} {effort_unit}", model.amplitude())),
        summary_footer: format!(
            "G={:.3} {effort_unit}   A(sin)={:+.3}   B(cos)={:+.3}   零位={:+.1}°   RMS={:.4} {effort_unit}",
            model.amplitude(),
            model.sin_coeff,
            model.cos_coeff,
            zero_rad.to_degrees(),
            model.fit_rms
        ),
        friction: None,
    }
}

#[derive(Clone, Copy)]
struct PanDrag {
    last: (f32, f32),
}

pub(crate) fn draw_characteristic_header(ui: &mut Ui, state: &mut CalibrationPageState) {
    let Some((title, subtitle, has_friction, has_scatter)) = state.chart.as_ref().map(|c| {
        (
            c.title.clone(),
            c.subtitle.clone(),
            c.friction.is_some(),
            !c.scatter.is_empty(),
        )
    }) else {
        return;
    };
    let theme = ui.native.theme();
    let mut changed_smooth = None;
    let mut reset = false;
    ui.container(
        Style::row()
            .w_fill()
            .px(10)
            .py(6)
            .gap(10)
            .items_center()
            .bg(theme.surface)
            .border(1.0, theme.border)
            .rounded(6),
        false,
        |ui| {
            let mut mode = state.show_characteristic;
            if w::segmented(
                ui,
                &mut mode,
                &[(true, "特性曲线"), (false, "过程波形")],
            ) {
                state.show_characteristic = mode;
            }
            ui.native
                .text(&title)
                .text_size(13)
                .font_semibold()
                .tooltip(&subtitle)
                .truncate();
            let (badge_text, badge_color) = match state.badge {
                CalibrationReviewBadge::Running => ("校准中", theme.accent),
                CalibrationReviewBadge::Pending => ("待选择写入 / 废弃", theme.warning),
                CalibrationReviewBadge::Committed => ("已写入 Flash", theme.success),
                CalibrationReviewBadge::Discarded => ("已废弃 (未写 Flash)", theme.danger),
            };
            ui.native
                .text(badge_text)
                .text_size(12)
                .font_semibold()
                .text_color(badge_color);
            ui.native.spacer();
            if state.show_characteristic {
                if has_friction {
                    let mut smooth = state.smooth_zero;
                    if ui.checkbox(&mut smooth, "过零平滑").changed() {
                        state.smooth_zero = smooth;
                        changed_smooth = Some(smooth);
                    }
                }
                if has_scatter {
                    ui.checkbox(&mut state.show_points, "实测点");
                }
                if w::small(ui, "自适应", w::Tone::Ghost)
                    .on_hover_text("重置坐标轴缩放 (也可双击画布)")
                    .clicked()
                {
                    reset = true;
                }
            }
        },
    );
    if let Some(smooth) = changed_smooth
        && let Some(chart) = state.chart.as_mut()
    {
        chart.refresh_friction_curves(smooth);
    }
    if reset {
        state.reset_zoom();
    }
}

pub(crate) fn draw_characteristic_panel(
    ui: &mut Ui,
    state: &mut CalibrationPageState,
    height: f32,
) {
    let Some(chart) = state.chart.as_ref() else {
        return;
    };
    let theme = ui.native.theme();
    let cursor_x = state.hover_x.unwrap_or(chart.default_cursor_x);
    let formula = chart.formula_readout(cursor_x, state.smooth_zero);

    ui.container(
        Style::column()
            .w_fill()
            .h(height.max(220.0))
            .p(10)
            .gap(6)
            .bg(theme.surface)
            .border(1.0, theme.border)
            .rounded(8),
        false,
        |ui| {
            // Monospace formula readout bar (modeled after user screenshot)
            ui.container(
                Style::row()
                    .w_fill()
                    .px(6)
                    .py(3)
                    .items_center(),
                false,
                |ui| {
                    ui.native
                        .text(formula)
                        .mono()
                        .text_size(12)
                        .text_color(theme.muted_foreground)
                        .truncate();
                },
            );
            ui.separator();

            // 2D XY Plot Canvas
            let canvas_h = (height - 108.0).max(140.0);
            draw_xy_canvas(ui, chart, &mut state.axes, &mut state.hover_x, state.show_points, &state.hidden_curves, canvas_h);

            // Clickable legend & parameter summary footer
            let mut toggle_curve = None;
            ui.container(
                Style::row()
                    .w_fill()
                    .px(4)
                    .gap(14)
                    .items_center(),
                false,
                |ui| {
                    let dark = theme.is_dark();
                    for (idx, curve) in chart.curves.iter().enumerate() {
                        let hidden = state.hidden_curves.contains(&idx);
                        let color = if hidden {
                            theme.muted_foreground.alpha(0.45)
                        } else {
                            curve.color.resolve(dark)
                        };
                        let prefix = match curve.pattern {
                            LinePattern::Solid => "━━",
                            LinePattern::Dashed => "╌╌",
                            LinePattern::Dotted => "┈┈",
                        };
                        let label = format!("{prefix} {}", curve.label);
                        let resp = ui
                            .native
                            .button(label)
                            .variant(crate::toolkit::ButtonVariant::Ghost)
                            .small()
                            .text_color(color)
                            .tooltip("点击显示/隐藏该分量曲线")
                            .response();
                        if resp.clicked() {
                            toggle_curve = Some(idx);
                        }
                    }
                    if state.show_points && !chart.scatter.is_empty() {
                        ui.native
                            .text(format!("● {}", chart.scatter_label))
                            .text_size(12)
                            .text_color(SeriesColor::Blue.resolve(dark));
                    }
                    ui.native.spacer();
                    ui.native
                        .text(&chart.summary_footer)
                        .mono()
                        .text_size(11.5)
                        .text_color(theme.muted_foreground)
                        .truncate();
                },
            );
            if let Some(idx) = toggle_curve {
                if !state.hidden_curves.remove(&idx) {
                    state.hidden_curves.insert(idx);
                }
            }
        },
    );
}

fn draw_xy_canvas(
    ui: &mut Ui,
    chart: &CalibrationChart,
    axes: &mut PlotAxes,
    hover_x: &mut Option<f64>,
    show_points: bool,
    hidden_curves: &HashSet<usize>,
    height: f32,
) {
    let ctx = ui.ctx().clone();
    let drag_id = ui.id().with(("cal-xy-drag", &chart.title));
    let mut drag = ctx.data(|d| d.get_temp::<PanDrag>(drag_id));
    let input = ui.native.input();
    let (pointer, pressed, released, down, wheel) = (
        input.pointer,
        input.pressed,
        input.released,
        input.down,
        input.scroll,
    );
    let before = (axes.x, axes.y, *hover_x);

    let native = ui
        .native
        .canvas(Sizing::FILL, height)
        .focusable()
        .aria_label(&chart.title)
        .paint(|p| {
            let (w, h) = p.size();
            let t = *p.theme();
            let dark = t.is_dark();
            p.rounded(Rect::new(0.0, 0.0, w, h), 6.0, t.background);
            p.opaque();

            let pad_l = 56.0_f32;
            let pad_r = 22.0_f32;
            let pad_t = 18.0_f32;
            let pad_b = 34.0_f32;
            let plot = gui::Rect::from_min_max(
                gui::pos2(pad_l, pad_t),
                gui::pos2((w - pad_r).max(pad_l + 40.0), (h - pad_b).max(pad_t + 40.0)),
            );

            let rect = p.response().rect();
            let local_pt = pointer.map(|(px, py)| (px - rect.x, py - rect.y));
            let in_plot = local_pt.filter(|&(lx, ly)| plot.contains(gui::pos2(lx, ly)));

            if p.response().double_clicked() {
                axes.x = chart.default_x;
                axes.y = chart.default_y;
            }

            if let Some(at) = in_plot {
                if wheel != 0.0 && p.response().hovered() {
                    let factor = (f64::from(wheel) * 0.003).exp().clamp(0.2, 5.0);
                    let cx = axes.x.0
                        + ((at.0 - plot.min.x) / plot.width()) as f64 * (axes.x.1 - axes.x.0);
                    let cy = axes.y.1
                        - ((at.1 - plot.min.y) / plot.height()) as f64 * (axes.y.1 - axes.y.0);
                    axes.x = (
                        cx + (axes.x.0 - cx) / factor,
                        cx + (axes.x.1 - cx) / factor,
                    );
                    axes.y = (
                        cy + (axes.y.0 - cy) / factor,
                        cy + (axes.y.1 - cy) / factor,
                    );
                }
                if pressed && p.response().pressed() {
                    drag = Some(PanDrag { last: at });
                }
            }
            if local_pt.is_none() && !down {
                drag = None;
            }
            if let (Some(at), Some(mut d)) = (local_pt, drag) {
                if down || released {
                    let dx = (at.0 - d.last.0) as f64 / plot.width() as f64 * (axes.x.1 - axes.x.0);
                    let dy =
                        (at.1 - d.last.1) as f64 / plot.height() as f64 * (axes.y.1 - axes.y.0);
                    axes.x = (axes.x.0 - dx, axes.x.1 - dx);
                    axes.y = (axes.y.0 + dy, axes.y.1 + dy);
                }
                d.last = at;
                drag = (!released && down).then_some(d);
            }

            if (axes.x.1 - axes.x.0).abs() < 1e-9 {
                axes.x.1 = axes.x.0 + 1.0;
            }
            if (axes.y.1 - axes.y.0).abs() < 1e-9 {
                axes.y.1 = axes.y.0 + 1.0;
            }

            *hover_x = in_plot
                .filter(|_| p.response().hovered())
                .map(|at| {
                    axes.x.0 + ((at.0 - plot.min.x) / plot.width()) as f64 * (axes.x.1 - axes.x.0)
                });

            let map_x = |x: f64| -> f32 {
                plot.min.x + ((x - axes.x.0) / (axes.x.1 - axes.x.0)) as f32 * plot.width()
            };
            let map_y = |y: f64| -> f32 {
                plot.max.y - ((y - axes.y.0) / (axes.y.1 - axes.y.0)) as f32 * plot.height()
            };

            // 1. Highlight zone (e.g. Stribeck low-speed peak band)
            if let Some(zone) = &chart.zone {
                let zx0 = map_x(zone.x_range.0).clamp(plot.min.x, plot.max.x);
                let zx1 = map_x(zone.x_range.1).clamp(plot.min.x, plot.max.x);
                let (zy0, zy1) = zone
                    .y_range
                    .map(|(ylo, yhi)| {
                        (
                            map_y(yhi).clamp(plot.min.y, plot.max.y),
                            map_y(ylo).clamp(plot.min.y, plot.max.y),
                        )
                    })
                    .unwrap_or((plot.min.y, plot.max.y));
                if (zx1 - zx0).abs() > 1.5 && (zy1 - zy0).abs() > 1.5 {
                    let shade = SeriesColor::Purple.resolve(dark).alpha(if dark { 0.11 } else { 0.08 });
                    p.rect(
                        Rect::new(zx0.min(zx1), zy0.min(zy1), (zx1 - zx0).abs(), (zy1 - zy0).abs()),
                        shade,
                    );
                }
            }

            // 2. Grid lines & axis tick labels
            let grid_color = t.border.alpha(if dark { 0.40 } else { 0.55 });
            let axis_color = t.muted_foreground.alpha(if dark { 0.42 } else { 0.50 });
            let tick_font = Font::mono(10.5);

            for x_tick in nice_ticks(axes.x.0, axes.x.1, 6) {
                let px = map_x(x_tick);
                if px >= plot.min.x - 0.5 && px <= plot.max.x + 0.5 {
                    p.line((px, plot.min.y), (px, plot.max.y), 0.7, grid_color);
                    let txt = format_axis_tick(x_tick, axes.x.1 - axes.x.0, true);
                    let tw = p.measure(tick_font, &txt);
                    p.text(
                        tick_font,
                        ((px - tw * 0.5).clamp(2.0, w - tw - 2.0), plot.max.y + 6.0),
                        txt,
                        t.muted_foreground,
                    );
                }
            }
            for y_tick in nice_ticks(axes.y.0, axes.y.1, 5) {
                let py = map_y(y_tick);
                if py >= plot.min.y - 0.5 && py <= plot.max.y + 0.5 {
                    p.line((plot.min.x, py), (plot.max.x, py), 0.7, grid_color);
                    let txt = format_axis_tick(y_tick, axes.y.1 - axes.y.0, false);
                    let tw = p.measure(tick_font, &txt);
                    p.text(
                        tick_font,
                        ((plot.min.x - tw - 6.0).max(2.0), py - 6.0),
                        txt,
                        t.muted_foreground,
                    );
                }
            }

            // Prominent zero crosshair lines (X = 0, Y = 0)
            if axes.x.0 <= 0.0 && axes.x.1 >= 0.0 {
                let x0 = map_x(0.0);
                p.line((x0, plot.min.y), (x0, plot.max.y), 1.2, axis_color);
            }
            if axes.y.0 <= 0.0 && axes.y.1 >= 0.0 {
                let y0 = map_y(0.0);
                p.line((plot.min.x, y0), (plot.max.x, y0), 1.2, axis_color);
            }

            // In-plot axis unit labels & top-right note (matching user screenshot layout)
            let label_font = Font::ui(11.5);
            p.text(
                label_font,
                (plot.min.x + 6.0, plot.min.y + 2.0),
                &chart.y_label,
                t.muted_foreground,
            );
            let x_lbl_w = p.measure(label_font, &chart.x_label);
            p.text(
                label_font,
                ((plot.max.x - x_lbl_w).max(plot.min.x), plot.max.y + 20.0),
                &chart.x_label,
                t.muted_foreground,
            );
            if let Some(note) = &chart.top_right_note {
                let nw = p.measure(label_font, note);
                if plot.width() > nw + 130.0 {
                    p.text(
                        label_font,
                        (plot.max.x - nw - 6.0, plot.min.y + 2.0),
                        note,
                        t.muted_foreground.alpha(0.85),
                    );
                }
            }

            // 3. Draw decomposed & total curves (clipped to plot rect)
            for (idx, curve) in chart.curves.iter().enumerate().rev() {
                if hidden_curves.contains(&idx) || curve.points.len() < 2 {
                    continue;
                }
                let color = curve.color.resolve(dark);
                draw_patterned_polyline(
                    p,
                    plot,
                    &curve.points,
                    &map_x,
                    &map_y,
                    curve.width,
                    color,
                    curve.pattern,
                );
            }

            // 4. Draw measured scatter points
            if show_points && !chart.scatter.is_empty() {
                let fill = SeriesColor::Blue.resolve(dark);
                let rim = t.background;
                for &[sx, sy] in &chart.scatter {
                    let px = map_x(sx);
                    let py = map_y(sy);
                    if plot.contains(gui::pos2(px, py)) {
                        draw_dot(p, (px, py), 4.2, rim);
                        draw_dot(p, (px, py), 3.1, fill);
                    }
                }
            }

            // 5. Highlight callout label (e.g. "低速峰值 ≈ 0.440 A")
            if let Some(zone) = &chart.zone {
                let lx = map_x(zone.label_at.0);
                let ly = map_y(zone.label_at.1);
                if lx >= plot.min.x - 10.0 && lx <= plot.max.x + 10.0 {
                    let callout_font = Font::ui(11.5);
                    let cw = p.measure(callout_font, &zone.label);
                    let tx = (lx + 6.0).min(plot.max.x - cw - 4.0).max(plot.min.x + 4.0);
                    let ty = (ly - 18.0).clamp(plot.min.y + 14.0, plot.max.y - 16.0);
                    p.text(
                        callout_font,
                        (tx, ty),
                        &zone.label,
                        SeriesColor::Blue.resolve(dark),
                    );
                }
            }

            // 6. Vertical cursor line & curve intersection dots
            let active_x = hover_x.unwrap_or(chart.default_cursor_x);
            let cx = map_x(active_x);
            if cx >= plot.min.x && cx <= plot.max.x {
                draw_vertical_dashed(
                    p,
                    cx,
                    plot.min.y,
                    plot.max.y,
                    1.0,
                    t.muted_foreground.alpha(0.45),
                );
                for (idx, curve) in chart.curves.iter().enumerate() {
                    if hidden_curves.contains(&idx) {
                        continue;
                    }
                    if let Some(yv) = interpolate_y(&curve.points, active_x) {
                        let cy = map_y(yv);
                        if cy >= plot.min.y && cy <= plot.max.y {
                            let c = curve.color.resolve(dark);
                            let r = if idx == 0 { 4.6 } else { 3.6 };
                            draw_dot(p, (cx, cy), r + 1.1, t.background);
                            draw_dot(p, (cx, cy), r, c);
                        }
                    }
                }
            }
        });

    ctx.data_mut(|d| {
        if let Some(drag) = drag {
            d.insert_temp(drag_id, drag);
        } else {
            d.remove::<PanDrag>(drag_id);
        }
    });
    ui.native.grab(&native);
    ui.native.grab_wheel(&native);
    if before != (axes.x, axes.y, *hover_x) {
        ui.native.request_repaint();
    }
}

fn draw_dot(p: &mut Painter<'_>, center: (f32, f32), radius: f32, color: Color) {
    let d = radius * 2.0;
    p.rounded(
        Rect::new(center.0 - radius, center.1 - radius, d, d),
        radius,
        color,
    );
}

fn draw_vertical_dashed(
    p: &mut Painter<'_>,
    x: f32,
    y_start: f32,
    y_end: f32,
    width: f32,
    color: Color,
) {
    let mut y = y_start;
    while y < y_end {
        let next = (y + 4.0).min(y_end);
        p.line((x, y), (x, next), width, color);
        y += 8.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_patterned_polyline(
    p: &mut Painter<'_>,
    clip: gui::Rect,
    points: &[[f64; 2]],
    map_x: &impl Fn(f64) -> f32,
    map_y: &impl Fn(f64) -> f32,
    width: f32,
    color: Color,
    pattern: LinePattern,
) {
    let (dash_px, gap_px) = match pattern {
        LinePattern::Solid => (f32::INFINITY, 0.0),
        LinePattern::Dashed => (7.0, 5.0),
        LinePattern::Dotted => (2.4, 3.8),
    };
    let mut phase = 0.0_f32;
    let period = dash_px + gap_px;

    for pair in points.windows(2) {
        let [x0, y0] = pair[0];
        let [x1, y1] = pair[1];
        if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
            continue;
        }
        // Skip wrap-around jumps (e.g. sawtooth +pi -> -pi)
        if (y1 - y0).abs() > 4.2 && (x1 - x0).abs() < 0.25 {
            continue;
        }
        let Some(((ax, ay), (bx, by))) =
            clip_segment_rect((map_x(x0), map_y(y0)), (map_x(x1), map_y(y1)), clip)
        else {
            continue;
        };
        if matches!(pattern, LinePattern::Solid) {
            p.line((ax, ay), (bx, by), width, color);
            continue;
        }
        let seg_len = (bx - ax).hypot(by - ay);
        if seg_len < 0.2 {
            continue;
        }
        let ux = (bx - ax) / seg_len;
        let uy = (by - ay) / seg_len;
        let mut pos = 0.0_f32;
        while pos < seg_len {
            let in_dash = phase < dash_px;
            let rem = if in_dash {
                dash_px - phase
            } else {
                period - phase
            };
            let step = rem.min(seg_len - pos).max(0.1);
            if in_dash {
                p.line(
                    (ax + ux * pos, ay + uy * pos),
                    (ax + ux * (pos + step), ay + uy * (pos + step)),
                    width,
                    color,
                );
            }
            pos += step;
            phase = (phase + step) % period;
        }
    }
}

fn clip_segment_rect(
    mut a: (f32, f32),
    mut b: (f32, f32),
    rect: gui::Rect,
) -> Option<((f32, f32), (f32, f32))> {
    const INSIDE: u8 = 0;
    const LEFT: u8 = 1;
    const RIGHT: u8 = 2;
    const TOP: u8 = 4;
    const BOTTOM: u8 = 8;

    let code = |(x, y): (f32, f32)| -> u8 {
        let mut c = INSIDE;
        if x < rect.min.x {
            c |= LEFT;
        } else if x > rect.max.x {
            c |= RIGHT;
        }
        if y < rect.min.y {
            c |= TOP;
        } else if y > rect.max.y {
            c |= BOTTOM;
        }
        c
    };

    let mut ca = code(a);
    let mut cb = code(b);
    for _ in 0..8 {
        if (ca | cb) == 0 {
            return Some((a, b));
        }
        if (ca & cb) != 0 {
            return None;
        }
        let out = if ca != 0 { ca } else { cb };
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let pt = if out & TOP != 0 {
            (a.0 + dx * (rect.min.y - a.1) / dy, rect.min.y)
        } else if out & BOTTOM != 0 {
            (a.0 + dx * (rect.max.y - a.1) / dy, rect.max.y)
        } else if out & RIGHT != 0 {
            (rect.max.x, a.1 + dy * (rect.max.x - a.0) / dx)
        } else {
            (rect.min.x, a.1 + dy * (rect.min.x - a.0) / dx)
        };
        if out == ca {
            a = pt;
            ca = code(a);
        } else {
            b = pt;
            cb = code(b);
        }
    }
    None
}

fn nice_ticks(min: f64, max: f64, target_count: usize) -> Vec<f64> {
    if !min.is_finite() || !max.is_finite() || max <= min {
        return vec![0.0];
    }
    let span = max - min;
    let raw_step = span / (target_count.max(2) as f64);
    let mag = 10.0_f64.powf(raw_step.log10().floor());
    let norm = raw_step / mag;
    let step = if norm <= 1.2 {
        1.0 * mag
    } else if norm <= 2.5 {
        2.0 * mag
    } else if norm <= 6.0 {
        5.0 * mag
    } else {
        10.0 * mag
    };
    if !step.is_finite() || step <= 0.0 {
        return vec![min, max];
    }
    let first = (min / step).ceil() as i64;
    let last = (max / step).floor() as i64;
    let mut ticks = Vec::new();
    for k in first..=last {
        let v = (k as f64) * step;
        ticks.push(if v.abs() < step * 1e-6 { 0.0 } else { v });
        if ticks.len() >= 16 {
            break;
        }
    }
    ticks
}

fn format_axis_tick(value: f64, span: f64, signed_positive: bool) -> String {
    let decimals = if span >= 20.0 {
        0
    } else if span >= 4.0 {
        1
    } else if span >= 0.8 {
        2
    } else {
        3
    };
    if value.abs() < 1e-9 {
        return if decimals == 0 || signed_positive {
            "0".into()
        } else {
            format!("{:.prec$}", 0.0, prec = decimals)
        };
    }
    if signed_positive && value > 0.0 {
        format!("+{value:.prec$}", prec = decimals)
    } else {
        format!("{value:.prec$}", prec = decimals)
    }
}
