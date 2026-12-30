use super::{
    catalog::MotionQuantity,
    waveform::{format_offset_number, round_captured_offset},
    *,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    f64::consts::TAU,
    fs,
    path::Path,
    sync::Arc,
};

const MAX_CSV_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CATEGORICAL_OPTIONS: usize = 64;
const MAX_FILTER_COLUMNS: usize = 3;
const PREVIEW_BUCKETS: usize = 120;
pub const FIXED_RATE_TIME_KEY: &str = "__none__";

fn default_scale() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrajectoryInterp {
    #[default]
    Linear,
    Step,
}

impl TrajectoryInterp {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "step" | "hold" | "zoh" => Self::Step,
            _ => Self::Linear,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Step => "step",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrajectoryChannelConfig {
    #[serde(default)]
    pub column: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default = "default_scale")]
    pub scale: f64,
    #[serde(default)]
    pub offset: f64,
    #[serde(default = "default_true")]
    pub auto_matched: bool,
}

impl Default for TrajectoryChannelConfig {
    fn default() -> Self {
        Self {
            column: String::new(),
            unit: String::new(),
            scale: 1.0,
            offset: 0.0,
            auto_matched: true,
        }
    }
}

impl TrajectoryChannelConfig {
    fn hash_into(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.column.hash(h);
        self.unit.hash(h);
        self.scale.to_bits().hash(h);
        self.offset.to_bits().hash(h);
        self.auto_matched.hash(h);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrajectoryPrefs {
    #[serde(default)]
    pub file_path: Option<String>,
    #[serde(default)]
    pub time_column: Option<String>,
    #[serde(default)]
    pub sample_rate_hz: Option<f64>,
    #[serde(default)]
    pub loop_enabled: Option<bool>,
    #[serde(default)]
    pub interp: Option<TrajectoryInterp>,
    #[serde(default)]
    pub filters: BTreeMap<String, String>,
    #[serde(default)]
    pub target: Option<TrajectoryChannelConfig>,
    #[serde(default)]
    pub velocity_ff: Option<TrajectoryChannelConfig>,
    #[serde(default)]
    pub torque_ff: Option<TrajectoryChannelConfig>,
}

#[derive(Clone, Debug)]
struct CategoricalFilterSpec {
    column: String,
    options: Vec<String>,
    codes: Vec<u16>,
    required: bool,
}

#[derive(Clone, Debug)]
struct ColumnData {
    name: String,
    numeric: Vec<f64>,
    finite_count: usize,
    int_values: Option<Vec<Option<i128>>>,
    wall_clock_s: Option<Vec<f64>>,
    explicit_time: bool,
    time_scale_s: Option<f64>,
}

#[derive(Clone, Debug)]
struct ParsedCsvTable {
    file_name: String,
    file_path: Option<String>,
    headerless: bool,
    total_rows: usize,
    columns: Vec<ColumnData>,
    col_by_name: HashMap<String, usize>,
    numeric_columns: Vec<String>,
    filters: Vec<CategoricalFilterSpec>,
}

#[derive(Clone, Debug, Default)]
struct CompiledChannel {
    values_native: Vec<f64>,
    min_native: f64,
    max_native: f64,
    preview: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, Default)]
struct CompiledTrajectory {
    times_s: Vec<f64>,
    point_count: usize,
    duration_s: f64,
    estimated_rate_hz: f64,
    time_options: Vec<(String, String)>,
    target: Option<CompiledChannel>,
    velocity_ff: Option<CompiledChannel>,
    torque_ff: Option<CompiledChannel>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::daemon) struct TrajectoryModeSpec<'a> {
    pub target_quantity: MotionQuantity,
    pub target_unit: &'a str,
    pub effort_unit: &'a str,
    pub has_vel_ff: bool,
    pub has_trq_ff: bool,
}

#[derive(Clone, Debug)]
pub struct TrajectoryRuntime {
    pub running: bool,
    pub started: Instant,
    pub time_column: String,
    pub sample_rate_hz: f64,
    pub loop_enabled: bool,
    pub interp: TrajectoryInterp,
    pub filters: BTreeMap<String, String>,
    pub target: TrajectoryChannelConfig,
    pub velocity_ff: TrajectoryChannelConfig,
    pub torque_ff: TrajectoryChannelConfig,
    table: Option<Arc<ParsedCsvTable>>,
    compiled: CompiledTrajectory,
    mode_signature: (String, String, String, bool, bool),
    pub(super) compile_generation: u64,
}

impl Default for TrajectoryRuntime {
    fn default() -> Self {
        Self {
            running: false,
            started: Instant::now(),
            time_column: FIXED_RATE_TIME_KEY.into(),
            sample_rate_hz: 1000.0,
            loop_enabled: false,
            interp: TrajectoryInterp::Linear,
            filters: BTreeMap::new(),
            target: TrajectoryChannelConfig::default(),
            velocity_ff: TrajectoryChannelConfig::default(),
            torque_ff: TrajectoryChannelConfig::default(),
            table: None,
            compiled: CompiledTrajectory::default(),
            mode_signature: Default::default(),
            compile_generation: 0,
        }
    }
}

fn quantity_tag(q: MotionQuantity) -> &'static str {
    match q {
        MotionQuantity::Position => "position",
        MotionQuantity::Velocity => "velocity",
        MotionQuantity::Effort => "effort",
        MotionQuantity::Other => "other",
    }
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            fields.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    fields.push(current.trim().to_owned());
    fields
}

fn split_tokens(name: &str) -> Vec<String> {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

fn detect_time_scale(header: &str) -> Option<(bool, f64)> {
    let lower = header.trim().to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "seconds"
            | "time_s"
            | "time"
            | "t"
            | "elapsed_s"
            | "timestamp_s"
            | "timestamp"
            | "t_s"
            | "sec"
            | "sys_s"
            | "system_s"
    ) {
        return Some((true, 1.0));
    }
    let tokens = split_tokens(&lower);
    let last = tokens.last().map(String::as_str)?;
    let scale = match last {
        "ns" | "nanos" | "nanoseconds" => 1e-9,
        "us" | "micros" | "microseconds" => 1e-6,
        "ms" | "millis" | "milliseconds" => 1e-3,
        "s" | "sec" | "secs" => {
            let prefix_ok = tokens.len() >= 2
                && tokens[..tokens.len() - 1].iter().any(|t| {
                    matches!(
                        t.as_str(),
                        "time"
                            | "timestamp"
                            | "elapsed"
                            | "t"
                            | "ts"
                            | "clock"
                            | "mono"
                            | "system"
                            | "sys"
                            | "host"
                    )
                });
            if !prefix_ok {
                return None;
            }
            1.0
        }
        _ => return None,
    };
    let time_like = tokens.len() == 1
        || tokens[..tokens.len() - 1].iter().any(|t| {
            matches!(
                t.as_str(),
                "time"
                    | "timestamp"
                    | "elapsed"
                    | "t"
                    | "ts"
                    | "clock"
                    | "mono"
                    | "system"
                    | "sys"
                    | "host"
                    | "hw"
                    | "mcu"
                    | "tick"
            )
        });
    time_like.then_some((true, scale))
}

fn parse_wall_clock_seconds(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if !trimmed.contains(':') {
        return None;
    }
    let clock_part = trimmed
        .rsplit_once(['T', ' '])
        .map_or(trimmed, |(_, tail)| tail.trim())
        .trim_end_matches('Z');
    let mut parts = clock_part.split(':');
    let first = parts.next()?;
    let second = parts.next()?;
    if let Some(third) = parts.next() {
        if parts.next().is_some() {
            return None;
        }
        let h: u32 = first.parse().ok()?;
        let m: u32 = second.parse().ok()?;
        let s: f64 = third.parse().ok()?;
        if h >= 24 || m >= 60 || !s.is_finite() || !(0.0..60.0).contains(&s) {
            return None;
        }
        Some(f64::from(h) * 3600.0 + f64::from(m) * 60.0 + s)
    } else {
        let m: u32 = first.parse().ok()?;
        let s: f64 = second.parse().ok()?;
        if !s.is_finite() || !(0.0..60.0).contains(&s) {
            return None;
        }
        Some(f64::from(m) * 60.0 + s)
    }
}

fn is_entity_filter_name(name: &str) -> bool {
    let tokens = split_tokens(name);
    tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "joint"
                | "joints"
                | "axis"
                | "motor"
                | "actuator"
                | "channel"
                | "dof"
                | "slave"
                | "node"
                | "device"
        )
    })
}

pub(in crate::daemon) fn unit_options_for(
    quantity: MotionQuantity,
    native_unit: &str,
) -> Vec<&'static str> {
    match quantity {
        MotionQuantity::Position => vec!["rad", "deg", "round"],
        MotionQuantity::Velocity => vec!["rad/s", "deg/s", "rpm"],
        MotionQuantity::Effort => match native_unit {
            "N·m" | "Nm" | "N.m" => vec!["N·m", "mN·m"],
            "A" | "mA" => vec!["A", "mA"],
            _ => vec!["A", "N·m"],
        },
        MotionQuantity::Other => match native_unit {
            "rad" | "deg" | "round" => vec!["rad", "deg", "round"],
            "rad/s" | "deg/s" | "rpm" => vec!["rad/s", "deg/s", "rpm"],
            "N·m" | "Nm" | "N.m" => vec!["N·m", "mN·m"],
            "A" | "mA" => vec!["A", "mA"],
            "%" => vec!["%"],
            _ => Vec::new(),
        },
    }
}

fn canonical_unit_label(raw: &str, quantity: MotionQuantity, native_unit: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let opts = unit_options_for(quantity, native_unit);
    let candidate = match lower.as_str() {
        "rad" | "radian" | "radians" => "rad",
        "deg" | "degree" | "degrees" => "deg",
        "round" | "rounds" | "rev" | "revs" | "turn" | "turns" => "round",
        "rad/s" | "rad_s" | "rads" => "rad/s",
        "deg/s" | "deg_s" | "degs" | "dps" | "degps" => "deg/s",
        "rpm" => "rpm",
        "nm" | "n.m" | "n·m" => "N·m",
        "mnm" | "mn.m" | "mn·m" => "mN·m",
        "a" | "amp" | "amps" => "A",
        "ma" => "mA",
        "%" => "%",
        _ => trimmed,
    };
    if opts.is_empty() {
        return native_unit.to_owned();
    }
    if opts.contains(&candidate) {
        return candidate.to_owned();
    }
    let def = match native_unit {
        "Nm" | "N.m" => "N·m",
        other => other,
    };
    if opts.contains(&def) {
        def.to_owned()
    } else {
        opts[0].to_owned()
    }
}

pub(in crate::daemon) fn detect_column_unit(
    col_name: &str,
    quantity: MotionQuantity,
    native_unit: &str,
) -> String {
    let lower = col_name.trim().to_ascii_lowercase();
    let tokens = split_tokens(&lower);
    let has_pair = |a: &[&str], b: &[&str]| -> bool {
        tokens
            .windows(2)
            .any(|w| a.contains(&w[0].as_str()) && b.contains(&w[1].as_str()))
    };
    match quantity {
        MotionQuantity::Position => {
            if tokens
                .iter()
                .any(|t| matches!(t.as_str(), "deg" | "degree" | "degrees"))
            {
                return "deg".into();
            }
            if tokens
                .iter()
                .any(|t| matches!(t.as_str(), "round" | "rounds" | "rev" | "turn" | "turns"))
            {
                return "round".into();
            }
            if tokens
                .iter()
                .any(|t| matches!(t.as_str(), "rad" | "radian" | "radians"))
            {
                return "rad".into();
            }
        }
        MotionQuantity::Velocity => {
            if lower.contains("deg/s")
                || has_pair(&["deg", "degree"], &["s", "sec"])
                || tokens
                    .iter()
                    .any(|t| matches!(t.as_str(), "dps" | "degps" | "degs"))
            {
                return "deg/s".into();
            }
            if tokens.iter().any(|t| t == "rpm") {
                return "rpm".into();
            }
            if lower.contains("rad/s")
                || has_pair(&["rad", "radian"], &["s", "sec"])
                || tokens.iter().any(|t| t == "rads")
            {
                return "rad/s".into();
            }
        }
        MotionQuantity::Effort => match native_unit {
            "N·m" | "Nm" | "N.m" => {
                if tokens.iter().any(|t| t == "mnm") {
                    return "mN·m".into();
                }
                return "N·m".into();
            }
            "A" | "mA" => {
                if tokens.iter().any(|t| t == "ma") {
                    return "mA".into();
                }
                if tokens
                    .iter()
                    .any(|t| matches!(t.as_str(), "a" | "amp" | "amps"))
                {
                    return "A".into();
                }
            }
            _ => {}
        },
        MotionQuantity::Other => {}
    }
    canonical_unit_label(native_unit, quantity, native_unit)
}

pub(in crate::daemon) fn unit_conversion_factor(
    csv_unit: &str,
    native_unit: &str,
    quantity: MotionQuantity,
) -> f64 {
    let src = canonical_unit_label(csv_unit, quantity, native_unit);
    let dst = canonical_unit_label(native_unit, quantity, native_unit);
    if src == dst {
        return 1.0;
    }
    match quantity {
        MotionQuantity::Position => {
            let to_rad = match src.as_str() {
                "deg" => std::f64::consts::PI / 180.0,
                "round" => TAU,
                _ => 1.0,
            };
            let from_rad = match dst.as_str() {
                "deg" => 180.0 / std::f64::consts::PI,
                "round" => 1.0 / TAU,
                _ => 1.0,
            };
            to_rad * from_rad
        }
        MotionQuantity::Velocity => {
            let to_rad_s = match src.as_str() {
                "deg/s" => std::f64::consts::PI / 180.0,
                "rpm" => TAU / 60.0,
                _ => 1.0,
            };
            let from_rad_s = match dst.as_str() {
                "deg/s" => 180.0 / std::f64::consts::PI,
                "rpm" => 60.0 / TAU,
                _ => 1.0,
            };
            to_rad_s * from_rad_s
        }
        MotionQuantity::Effort => match (src.as_str(), dst.as_str()) {
            ("mA", "A") | ("mN·m", "N·m") => 1e-3,
            ("A", "mA") | ("N·m", "mN·m") => 1e3,
            _ => 1.0,
        },
        MotionQuantity::Other => 1.0,
    }
}

fn is_auxiliary_non_command_column(name: &str) -> bool {
    if detect_time_scale(name).is_some() {
        return true;
    }
    let tokens = split_tokens(name);
    if tokens.is_empty() {
        return true;
    }
    if tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "error"
                | "err"
                | "status"
                | "statusword"
                | "controlword"
                | "flag"
                | "flags"
                | "mode"
                | "seq"
                | "sequence"
                | "valid"
                | "fault"
                | "temp"
                | "temperature"
                | "voltage"
                | "vbus"
        )
    }) {
        return true;
    }
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "sample_index" | "index" | "idx" | "frame" | "row" | "step_index"
    )
}

fn column_mentions_foreign_effort_unit(name: &str, effort_unit: &str) -> bool {
    let tokens = split_tokens(name);
    let is_torque_channel = matches!(effort_unit, "N·m" | "Nm" | "N.m");
    let mentions_nm = tokens.iter().any(|t| matches!(t.as_str(), "nm" | "mnm"));
    let mentions_amp = tokens
        .iter()
        .any(|t| matches!(t.as_str(), "a" | "ma" | "amp" | "amps" | "iq" | "id"));
    if is_torque_channel {
        mentions_amp && !mentions_nm
    } else {
        mentions_nm && !mentions_amp
    }
}

fn score_target_column(
    name: &str,
    quantity: MotionQuantity,
    effort_unit: &str,
    headerless: bool,
    numeric_rank: usize,
    numeric_total: usize,
    time_col: &str,
) -> i32 {
    if name == time_col || is_auxiliary_non_command_column(name) {
        return -1;
    }
    if headerless {
        if numeric_total == 1 && numeric_rank == 0 {
            return 50;
        }
        if numeric_total >= 2 && name != time_col && numeric_rank <= 1 {
            return 45 - (numeric_rank as i32);
        }
        return -1;
    }
    let lower = name.trim().to_ascii_lowercase();
    let tokens = split_tokens(&lower);
    let is_cmd = tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "cmd" | "target" | "ref" | "des" | "desired" | "setpoint"
        )
    });
    let is_vel = lower.contains("deg/s")
        || lower.contains("rad/s")
        || tokens.windows(2).any(|w| {
            matches!(w[0].as_str(), "deg" | "rad") && matches!(w[1].as_str(), "s" | "sec")
        })
        || tokens.iter().any(|t| {
            matches!(
                t.as_str(),
                "qd" | "dq" | "vel" | "velocity" | "speed" | "omega" | "rpm" | "dps" | "vff"
            )
        });
    let is_eff = tokens.iter().any(|t| {
        matches!(
            t.as_str(),
            "effort" | "torque" | "trq" | "tau" | "iq" | "current" | "cur" | "nm" | "mnm"
        )
    });
    let is_pos = !is_vel
        && !is_eff
        && tokens.iter().any(|t| {
            matches!(
                t.as_str(),
                "q" | "pos" | "position" | "angle" | "theta" | "deg" | "rad" | "round"
            )
        });

    match quantity {
        MotionQuantity::Position => {
            if is_vel || is_eff {
                return -1;
            }
            if is_cmd && is_pos {
                return 100;
            }
            if matches!(
                lower.as_str(),
                "target" | "rxpdo.target" | "cmd" | "command" | "ref"
            ) {
                return 90;
            }
            if is_pos {
                return 75;
            }
            if numeric_total == 1 { 40 } else { -1 }
        }
        MotionQuantity::Velocity => {
            if is_eff || (is_pos && !is_vel) {
                return -1;
            }
            if is_cmd && is_vel {
                return 100;
            }
            if matches!(
                lower.as_str(),
                "target" | "rxpdo.target" | "cmd" | "command" | "ref"
            ) {
                return 90;
            }
            if is_vel {
                return 80;
            }
            if numeric_total == 1 { 40 } else { -1 }
        }
        MotionQuantity::Effort => {
            if is_vel || is_pos || column_mentions_foreign_effort_unit(name, effort_unit) {
                return -1;
            }
            if is_cmd && is_eff {
                return 100;
            }
            if matches!(
                lower.as_str(),
                "target" | "rxpdo.target" | "cmd" | "command" | "ref"
            ) {
                return 90;
            }
            if is_eff {
                return 80;
            }
            if numeric_total == 1 { 40 } else { -1 }
        }
        MotionQuantity::Other => {
            if matches!(
                lower.as_str(),
                "target" | "rxpdo.target" | "cmd" | "command" | "value"
            ) {
                return 90;
            }
            if numeric_total == 1 { 40 } else { -1 }
        }
    }
}

fn score_velocity_ff_column(name: &str, time_col: &str, target_col: &str) -> i32 {
    if name == time_col || name == target_col || is_auxiliary_non_command_column(name) {
        return -1;
    }
    let lower = name.trim().to_ascii_lowercase();
    let tokens = split_tokens(&lower);
    let has_ff = tokens
        .iter()
        .any(|t| matches!(t.as_str(), "ff" | "vff" | "feedforward"));
    let is_vel = lower.contains("deg/s")
        || lower.contains("rad/s")
        || tokens.windows(2).any(|w| {
            matches!(w[0].as_str(), "deg" | "rad") && matches!(w[1].as_str(), "s" | "sec")
        })
        || tokens.iter().any(|t| {
            matches!(
                t.as_str(),
                "qd" | "dq" | "vel" | "velocity" | "speed" | "omega" | "rpm" | "dps" | "vff"
            )
        });
    if !is_vel {
        return -1;
    }
    if has_ff {
        100
    } else if tokens
        .iter()
        .any(|t| matches!(t.as_str(), "cmd" | "ref" | "des"))
    {
        90
    } else {
        75
    }
}

fn score_torque_ff_column(
    name: &str,
    effort_unit: &str,
    time_col: &str,
    target_col: &str,
    vel_col: &str,
) -> i32 {
    if name == time_col
        || name == target_col
        || name == vel_col
        || is_auxiliary_non_command_column(name)
        || column_mentions_foreign_effort_unit(name, effort_unit)
    {
        return -1;
    }
    let lower = name.trim().to_ascii_lowercase();
    let tokens = split_tokens(&lower);
    let has_ff = tokens
        .iter()
        .any(|t| matches!(t.as_str(), "ff" | "tff" | "qff" | "feedforward"));
    let is_torque_unit = matches!(effort_unit, "N·m" | "Nm" | "N.m");
    let is_eff = if is_torque_unit {
        tokens.iter().any(|t| {
            matches!(
                t.as_str(),
                "torque" | "trq" | "tau" | "effort" | "nm" | "mnm" | "tff"
            )
        })
    } else {
        tokens.iter().any(|t| {
            matches!(
                t.as_str(),
                "iq" | "current" | "cur" | "torque_ff" | "torqueff" | "qff" | "tff"
            )
        })
    };
    if !is_eff {
        return -1;
    }
    if has_ff {
        100
    } else if tokens
        .iter()
        .any(|t| matches!(t.as_str(), "cmd" | "ref" | "des"))
    {
        90
    } else {
        75
    }
}

fn deduplicate_headers(raw: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(raw.len());
    let mut counts: HashMap<String, usize> = HashMap::with_capacity(raw.len());
    for (idx, item) in raw.into_iter().enumerate() {
        let base = if item.trim().is_empty() {
            format!("col_{}", idx + 1)
        } else {
            item.trim().to_owned()
        };
        let entry = counts.entry(base.clone()).or_insert(0);
        *entry += 1;
        if *entry == 1 {
            out.push(base);
        } else {
            out.push(format!("{base}_{}", *entry));
        }
    }
    out
}

fn check_rows_strictly_increasing(col: &ColumnData, rows: &[usize]) -> bool {
    if rows.len() < 2 {
        return rows.len() == 1;
    }
    if let Some(ints) = &col.int_values {
        let mut prev: Option<i128> = None;
        let mut count = 0usize;
        for &r in rows {
            if let Some(v) = ints[r] {
                if let Some(p) = prev
                    && v <= p
                {
                    return false;
                }
                prev = Some(v);
                count += 1;
            }
        }
        return count >= 2;
    }
    if let Some(wc) = &col.wall_clock_s {
        let mut prev: Option<f64> = None;
        let mut offset = 0.0;
        let mut count = 0usize;
        for &r in rows {
            let v = wc[r];
            if v.is_finite() {
                let mut cur = v + offset;
                if let Some(p) = prev {
                    if cur + 43_200.0 < p {
                        offset += 86_400.0;
                        cur = v + offset;
                    }
                    if cur <= p + 1e-9 {
                        return false;
                    }
                }
                prev = Some(cur);
                count += 1;
            }
        }
        return count >= 2;
    }
    let mut prev: Option<f64> = None;
    let mut count = 0usize;
    for &r in rows {
        let v = col.numeric[r];
        if v.is_finite() {
            if let Some(p) = prev
                && v <= p + 1e-12
            {
                return false;
            }
            prev = Some(v);
            count += 1;
        }
    }
    count >= 2
}

fn check_rows_monotonic_non_decreasing(col: &ColumnData, rows: &[usize]) -> bool {
    if rows.is_empty() {
        return false;
    }
    if rows.len() == 1 {
        return col.numeric[rows[0]].is_finite()
            || col
                .wall_clock_s
                .as_ref()
                .is_some_and(|w| w[rows[0]].is_finite())
            || col
                .int_values
                .as_ref()
                .is_some_and(|iv| iv[rows[0]].is_some());
    }
    if let Some(ints) = &col.int_values {
        let mut first: Option<i128> = None;
        let mut prev: Option<i128> = None;
        let mut offset: i128 = 0;
        let mut count = 0usize;
        for &r in rows {
            if let Some(raw_v) = ints[r] {
                if let Some(p_raw) = prev {
                    let is_u32_wrap = first
                        .is_some_and(|f| (0..=i128::from(u32::MAX)).contains(&f))
                        && p_raw - (raw_v + offset) > 2_147_483_648;
                    if is_u32_wrap {
                        offset += 4_294_967_296;
                    }
                    if raw_v + offset < p_raw {
                        return false;
                    }
                } else {
                    first = Some(raw_v);
                }
                prev = Some(raw_v + offset);
                count += 1;
            }
        }
        return count >= 2 && prev.zip(first).is_some_and(|(p, f)| p > f);
    }
    if let Some(wc) = &col.wall_clock_s {
        let mut first: Option<f64> = None;
        let mut prev: Option<f64> = None;
        let mut offset = 0.0;
        let mut count = 0usize;
        for &r in rows {
            let v = wc[r];
            if v.is_finite() {
                let mut cur = v + offset;
                if let Some(p) = prev {
                    if cur + 43_200.0 < p {
                        offset += 86_400.0;
                        cur = v + offset;
                    }
                    if cur + 1e-6 < p {
                        return false;
                    }
                } else {
                    first = Some(cur);
                }
                prev = Some(cur.max(prev.unwrap_or(cur)));
                count += 1;
            }
        }
        return count >= 2 && prev.zip(first).is_some_and(|(p, f)| p > f + 1e-9);
    }
    let mut first: Option<f64> = None;
    let mut prev: Option<f64> = None;
    let mut count = 0usize;
    for &r in rows {
        let v = col.numeric[r];
        if v.is_finite() {
            if let Some(p) = prev {
                if v + 1e-9 < p {
                    return false;
                }
            } else {
                first = Some(v);
            }
            prev = Some(v.max(prev.unwrap_or(v)));
            count += 1;
        }
    }
    count >= 2 && prev.zip(first).is_some_and(|(p, f)| p > f + 1e-12)
}

fn parse_csv_table(
    text: &str,
    file_name: String,
    file_path: Option<String>,
) -> Result<ParsedCsvTable, String> {
    let mut non_empty_lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .peekable();
    let first_line = non_empty_lines
        .next()
        .ok_or_else(|| "CSV 文件为空".to_owned())?
        .trim_start_matches('\u{feff}');
    let first_cells = parse_csv_line(first_line);
    if first_cells.is_empty() || first_cells.iter().all(String::is_empty) {
        return Err("CSV 表头为空".into());
    }
    let headerless = first_cells.iter().any(|s| !s.is_empty())
        && first_cells
            .iter()
            .filter(|s| !s.is_empty())
            .all(|s| s.parse::<f64>().is_ok_and(f64::is_finite));

    let headers = if headerless {
        (0..first_cells.len())
            .map(|i| format!("col_{}", i + 1))
            .collect::<Vec<_>>()
    } else {
        deduplicate_headers(first_cells.clone())
    };
    let col_count = headers.len();
    let est_rows = text.as_bytes().iter().filter(|&&b| b == b'\n').count() + 1;

    let time_hints: Vec<Option<(bool, f64)>> =
        headers.iter().map(|h| detect_time_scale(h)).collect();

    let mut numeric_cols: Vec<Vec<f64>> = (0..col_count)
        .map(|_| Vec::with_capacity(est_rows))
        .collect();
    let mut finite_counts = vec![0usize; col_count];
    let mut non_empty_counts = vec![0usize; col_count];
    let mut int_cols: Vec<Option<Vec<Option<i128>>>> = time_hints
        .iter()
        .map(|hint| {
            hint.is_some_and(|(_, sc)| sc < 1.0)
                .then(|| Vec::with_capacity(est_rows))
        })
        .collect();
    let mut wall_cols: Vec<Vec<f64>> = (0..col_count).map(|_| Vec::new()).collect();
    let mut wall_counts = vec![0usize; col_count];

    let mut cat_maps: Vec<Option<(HashMap<String, u16>, Vec<String>, Vec<u16>)>> = (0..col_count)
        .map(|_| Some((HashMap::new(), Vec::new(), Vec::with_capacity(est_rows))))
        .collect();

    let mut total_rows = 0usize;

    let mut ingest_row = |line_str: &str, pre_split: Option<&[String]>| {
        let row_idx = total_rows;
        total_rows += 1;
        let owned_cells: Vec<String>;
        let mut plain_iter = if pre_split.is_none() && !line_str.contains('"') {
            Some(line_str.split(',').map(str::trim))
        } else {
            None
        };
        let slice_cells: Option<&[String]> = if let Some(ps) = pre_split {
            Some(ps)
        } else if plain_iter.is_none() {
            owned_cells = parse_csv_line(line_str);
            Some(&owned_cells)
        } else {
            None
        };

        for c in 0..col_count {
            let cell = if let Some(it) = &mut plain_iter {
                it.next().unwrap_or("")
            } else if let Some(sc) = slice_cells {
                sc.get(c).map_or("", String::as_str)
            } else {
                ""
            };

            if !cell.is_empty() {
                non_empty_counts[c] += 1;
            }

            let parsed_f64 = if cell.is_empty() {
                None
            } else {
                cell.parse::<f64>().ok().filter(|v| v.is_finite())
            };

            if let Some(v) = parsed_f64 {
                numeric_cols[c].push(v);
                finite_counts[c] += 1;
            } else {
                numeric_cols[c].push(f64::NAN);
            }

            if let Some(int_vec) = &mut int_cols[c] {
                let parsed_int = if cell.is_empty() {
                    None
                } else {
                    cell.parse::<i128>().ok()
                };
                int_vec.push(parsed_int);
            }

            if parsed_f64.is_none() && cell.contains(':') {
                if let Some(sec) = parse_wall_clock_seconds(cell) {
                    if wall_cols[c].len() < row_idx {
                        wall_cols[c].resize(row_idx, f64::NAN);
                    }
                    wall_cols[c].push(sec);
                    wall_counts[c] += 1;
                } else if !wall_cols[c].is_empty() {
                    wall_cols[c].push(f64::NAN);
                }
            } else if !wall_cols[c].is_empty() {
                wall_cols[c].push(f64::NAN);
            }

            if parsed_f64.is_some() {
                cat_maps[c] = None;
            } else if let Some((dict, opts, codes)) = &mut cat_maps[c] {
                if cell.is_empty() {
                    codes.push(u16::MAX);
                } else if let Some(&code) = dict.get(cell) {
                    codes.push(code);
                } else if opts.len() < MAX_CATEGORICAL_OPTIONS {
                    let code = opts.len() as u16;
                    let s = cell.to_owned();
                    dict.insert(s.clone(), code);
                    opts.push(s);
                    codes.push(code);
                } else {
                    cat_maps[c] = None;
                }
            }
        }
    };

    if headerless {
        ingest_row("", Some(&first_cells));
    }
    for line in non_empty_lines {
        ingest_row(line, None);
    }

    if total_rows == 0 {
        return Err("CSV 文件中没有有效的数据行".into());
    }

    let mut columns = Vec::with_capacity(col_count);
    let mut col_by_name = HashMap::with_capacity(col_count);
    let mut numeric_columns = Vec::new();
    let mut raw_filters = Vec::new();

    for c in 0..col_count {
        let name = headers[c].clone();
        col_by_name.insert(name.clone(), c);
        let non_empty = non_empty_counts[c];
        let is_wall = wall_counts[c] > 0 && wall_counts[c] * 2 >= non_empty.max(1);
        let wall_clock_s = if is_wall {
            if wall_cols[c].len() < total_rows {
                wall_cols[c].resize(total_rows, f64::NAN);
            }
            Some(std::mem::take(&mut wall_cols[c]))
        } else {
            None
        };
        let int_values = int_cols[c]
            .take()
            .filter(|iv| iv.iter().any(Option::is_some));
        let (explicit_time, time_scale_s) = match time_hints[c] {
            Some((exp, sc)) => (exp, Some(sc)),
            None if is_wall => (true, Some(1.0)),
            None => (false, None),
        };
        let finite_count = finite_counts[c];
        if finite_count > 0 && !is_wall {
            numeric_columns.push(name.clone());
        } else if !is_wall
            && finite_count == 0
            && let Some((_, opts, codes)) = cat_maps[c].take()
            && (2..=MAX_CATEGORICAL_OPTIONS).contains(&opts.len())
            && opts.len() < total_rows
        {
            raw_filters.push((name.clone(), opts, codes));
        }

        columns.push(ColumnData {
            name,
            numeric: std::mem::take(&mut numeric_cols[c]),
            finite_count,
            int_values,
            wall_clock_s,
            explicit_time,
            time_scale_s,
        });
    }

    if numeric_columns.is_empty() {
        return Err("CSV 文件中未找到可解析的数值列".into());
    }

    raw_filters.sort_by_key(|(name, _, _)| !is_entity_filter_name(name));
    raw_filters.truncate(MAX_FILTER_COLUMNS);

    let time_probe_cols: Vec<usize> = (0..col_count)
        .filter(|&c| {
            columns[c].explicit_time
                || matches!(
                    columns[c].name.trim().to_ascii_lowercase().as_str(),
                    "sample_index" | "index" | "seq"
                )
        })
        .collect();

    let mut active_rows: Vec<usize> = (0..total_rows).collect();
    let mut filters = Vec::with_capacity(raw_filters.len());
    for (c_name, opts, codes) in raw_filters {
        let entity_named = is_entity_filter_name(&c_name);
        let first_val_rows: Vec<usize> = active_rows
            .iter()
            .copied()
            .filter(|&r| codes[r] == 0)
            .collect();
        let resolves_interleaving = !time_probe_cols.is_empty()
            && time_probe_cols.iter().any(|&tc| {
                !check_rows_strictly_increasing(&columns[tc], &active_rows)
                    && check_rows_strictly_increasing(&columns[tc], &first_val_rows)
            });
        let required = entity_named || resolves_interleaving;
        if required && !first_val_rows.is_empty() {
            active_rows = first_val_rows;
        }
        filters.push(CategoricalFilterSpec {
            column: c_name,
            options: opts,
            codes,
            required,
        });
    }

    Ok(ParsedCsvTable {
        file_name,
        file_path,
        headerless,
        total_rows,
        columns,
        col_by_name,
        numeric_columns,
        filters,
    })
}

fn build_preview(times_s: &[f64], values: &[f64]) -> Vec<[f64; 2]> {
    let n = values.len().min(times_s.len());
    if n == 0 {
        return Vec::new();
    }
    if n <= PREVIEW_BUCKETS * 2 {
        return (0..n).map(|i| [times_s[i], values[i]]).collect();
    }
    let mut out = Vec::with_capacity(PREVIEW_BUCKETS * 2 + 2);
    out.push([times_s[0], values[0]]);
    let inner_len = n.saturating_sub(2);
    if inner_len > 0 {
        let buckets = PREVIEW_BUCKETS.min(inner_len);
        for b in 0..buckets {
            let start = 1 + (b * inner_len) / buckets;
            let end = (1 + ((b + 1) * inner_len) / buckets)
                .max(start + 1)
                .min(n - 1);
            let mut i_min = start;
            let mut i_max = start;
            for i in (start + 1)..end {
                if values[i] < values[i_min] {
                    i_min = i;
                }
                if values[i] > values[i_max] {
                    i_max = i;
                }
            }
            let (first, second) = if i_min <= i_max {
                (i_min, i_max)
            } else {
                (i_max, i_min)
            };
            out.push([times_s[first], values[first]]);
            if second != first {
                out.push([times_s[second], values[second]]);
            }
        }
    }
    let last = [times_s[n - 1], values[n - 1]];
    if out
        .last()
        .is_none_or(|p| (p[0] - last[0]).abs() > 1e-12 || (p[1] - last[1]).abs() > 1e-12)
    {
        out.push(last);
    }
    out
}

fn compile_channel_series(
    col: &ColumnData,
    rows: &[usize],
    times_s: &[f64],
    factor: f64,
) -> Option<CompiledChannel> {
    let n = rows.len().min(times_s.len());
    if n == 0 {
        return None;
    }
    let mut values = vec![f64::NAN; n];
    let mut first_valid: Option<(usize, f64)> = None;
    let mut prev_valid: Option<(usize, f64)> = None;

    for (i, &r) in rows.iter().take(n).enumerate() {
        let raw = col.numeric[r];
        if raw.is_finite() {
            let v = raw * factor;
            values[i] = v;
            if first_valid.is_none() {
                first_valid = Some((i, v));
            }
            if let Some((p_idx, p_val)) = prev_valid
                && i > p_idx + 1
            {
                let t0 = times_s[p_idx];
                let dt = (times_s[i] - t0).max(1e-12);
                for (j, slot) in values.iter_mut().enumerate().take(i).skip(p_idx + 1) {
                    let alpha = ((times_s[j] - t0) / dt).clamp(0.0, 1.0);
                    *slot = p_val + alpha * (v - p_val);
                }
            }
            prev_valid = Some((i, v));
        }
    }

    let (first_idx, first_val) = first_valid?;
    for slot in values.iter_mut().take(first_idx) {
        *slot = first_val;
    }
    if let Some((last_idx, last_val)) = prev_valid {
        for slot in values.iter_mut().skip(last_idx + 1) {
            *slot = last_val;
        }
    }

    let mut min_native = f64::INFINITY;
    let mut max_native = f64::NEG_INFINITY;
    for &v in &values {
        min_native = min_native.min(v);
        max_native = max_native.max(v);
    }
    let preview = build_preview(times_s, &values);
    Some(CompiledChannel {
        values_native: values,
        min_native,
        max_native,
        preview,
    })
}

fn extract_time_series(
    table: &ParsedCsvTable,
    rows: &[usize],
    time_column: &str,
    sample_rate_hz: f64,
) -> Result<(Vec<usize>, Vec<f64>), String> {
    if rows.is_empty() {
        return Err("当前筛选条件下没有匹配的轨迹数据行".into());
    }
    let fallback_dt = 1.0 / sample_rate_hz.clamp(1.0, 50_000.0);
    if time_column == FIXED_RATE_TIME_KEY || time_column.is_empty() {
        let times = (0..rows.len()).map(|i| i as f64 * fallback_dt).collect();
        return Ok((rows.to_vec(), times));
    }
    let &col_idx = table
        .col_by_name
        .get(time_column)
        .ok_or_else(|| format!("未找到时间列: {time_column}"))?;
    let col = &table.columns[col_idx];

    let mut raw_rel = vec![f64::NAN; rows.len()];
    if let Some(ints) = &col.int_values {
        let scale = col.time_scale_s.unwrap_or(1.0);
        let origin = rows
            .iter()
            .find_map(|&r| ints[r])
            .ok_or_else(|| format!("时间列 {time_column} 中无有效时间戳"))?;
        let allow_u32_wrap = (0..=i128::from(u32::MAX)).contains(&origin);
        let mut offset: i128 = 0;
        let mut prev = origin;
        for (i, &r) in rows.iter().enumerate() {
            if let Some(v) = ints[r] {
                if allow_u32_wrap && prev - (v + offset) > 2_147_483_648 {
                    offset += 4_294_967_296;
                }
                let cur = v + offset;
                if cur < prev {
                    return Err(format!(
                        "时间列 {time_column} 存在倒退时间戳, 请先按关节/分组筛选或改用固定采样率"
                    ));
                }
                prev = cur;
                raw_rel[i] = ((cur - origin) as f64) * scale;
            }
        }
    } else if let Some(wc) = &col.wall_clock_s {
        let origin = rows
            .iter()
            .map(|&r| wc[r])
            .find(|v| v.is_finite())
            .ok_or_else(|| format!("时间列 {time_column} 中无有效时刻"))?;
        let mut offset = 0.0;
        let mut prev = origin;
        for (i, &r) in rows.iter().enumerate() {
            let v = wc[r];
            if v.is_finite() {
                let mut cur = v + offset;
                if cur + 43_200.0 < prev {
                    offset += 86_400.0;
                    cur = v + offset;
                }
                if cur + 1e-6 < prev {
                    return Err(format!(
                        "时间列 {time_column} 存在倒退时刻, 请先按关节/分组筛选或改用固定采样率"
                    ));
                }
                let clamped = cur.max(prev);
                prev = clamped;
                raw_rel[i] = (clamped - origin).max(0.0);
            }
        }
    } else {
        let scale = col.time_scale_s.unwrap_or(1.0);
        let origin = rows
            .iter()
            .map(|&r| col.numeric[r])
            .find(|v| v.is_finite())
            .ok_or_else(|| format!("时间列 {time_column} 中无有效数值"))?;
        let mut prev = origin;
        for (i, &r) in rows.iter().enumerate() {
            let v = col.numeric[r];
            if v.is_finite() {
                if v + 1e-9 < prev {
                    return Err(format!(
                        "时间列 {time_column} 非单调递增, 请先按关节/分组筛选或改用固定采样率"
                    ));
                }
                let clamped = v.max(prev);
                prev = clamped;
                raw_rel[i] = ((clamped - origin) * scale).max(0.0);
            }
        }
    }

    let first_idx = raw_rel
        .iter()
        .position(|v| v.is_finite())
        .ok_or_else(|| format!("时间列 {time_column} 无有效数据"))?;
    let first_t = raw_rel[first_idx];
    for (i, slot) in raw_rel.iter_mut().enumerate().take(first_idx) {
        *slot = (first_t - (first_idx - i) as f64 * fallback_dt).max(0.0);
    }
    let mut anchor = (first_idx, first_t);
    for i in (first_idx + 1)..raw_rel.len() {
        if raw_rel[i].is_finite() {
            let cur_t = raw_rel[i];
            let (a_idx, a_t) = anchor;
            if i > a_idx + 1 {
                let span = (i - a_idx) as f64;
                for (j, slot) in raw_rel.iter_mut().enumerate().take(i).skip(a_idx + 1) {
                    *slot = a_t + (cur_t - a_t) * ((j - a_idx) as f64 / span);
                }
            }
            anchor = (i, cur_t);
        }
    }
    let (last_idx, last_t) = anchor;
    for (j, slot) in raw_rel.iter_mut().enumerate().skip(last_idx + 1) {
        *slot = last_t + (j - last_idx) as f64 * fallback_dt;
    }

    let t0 = raw_rel[0];
    let mut kept_rows = Vec::with_capacity(rows.len());
    let mut kept_times: Vec<f64> = Vec::with_capacity(rows.len());
    for (i, &r) in rows.iter().enumerate() {
        let t = (raw_rel[i] - t0).max(0.0);
        if let Some(last) = kept_times.last_mut()
            && (t - *last).abs() <= 1e-12
        {
            *last = t;
            if let Some(kr) = kept_rows.last_mut() {
                *kr = r;
            }
            continue;
        }
        kept_rows.push(r);
        kept_times.push(t);
    }
    Ok((kept_rows, kept_times))
}

impl TrajectoryRuntime {
    pub fn is_loaded(&self) -> bool {
        self.table.is_some() && self.compiled.point_count > 0
    }

    pub fn duration_s(&self) -> f64 {
        self.compiled.duration_s
    }

    pub fn elapsed_s(&self) -> f64 {
        if !self.running {
            return 0.0;
        }
        let raw = self.started.elapsed().as_secs_f64();
        let dur = self.compiled.duration_s;
        if dur <= 1e-9 {
            0.0
        } else if self.loop_enabled {
            raw.rem_euclid(dur)
        } else {
            raw.min(dur)
        }
    }

    pub fn is_finished(&self, elapsed_s: f64) -> bool {
        if self.loop_enabled || !self.is_loaded() {
            return false;
        }
        if self.compiled.duration_s <= 1e-9 {
            elapsed_s >= 1e-3
        } else {
            elapsed_s >= self.compiled.duration_s
        }
    }

    pub fn has_any_active_channel(&self, has_vel_ff: bool, has_trq_ff: bool) -> bool {
        self.compiled.target.is_some()
            || (has_vel_ff && self.compiled.velocity_ff.is_some())
            || (has_trq_ff && self.compiled.torque_ff.is_some())
    }

    pub fn first_scaled_native(&self, channel: &str) -> Option<f64> {
        self.first_scaled_native_with_scale(channel, None)
    }

    pub fn first_scaled_native_with_scale(
        &self,
        channel: &str,
        scale_override: Option<f64>,
    ) -> Option<f64> {
        let (comp, cfg) = match channel {
            "velocityFf" | "velocity_ff" => (&self.compiled.velocity_ff, &self.velocity_ff),
            "torqueFf" | "torque_ff" => (&self.compiled.torque_ff, &self.torque_ff),
            _ => (&self.compiled.target, &self.target),
        };
        let first = comp.as_ref()?.values_native.first().copied()?;
        let sc = scale_override
            .filter(|v| v.is_finite())
            .unwrap_or(cfg.scale);
        Some(first * sc)
    }

    fn eval_compiled(
        &self,
        ch: &CompiledChannel,
        cfg: &TrajectoryChannelConfig,
        elapsed_s: f64,
    ) -> f64 {
        let vals = &ch.values_native;
        let times = &self.compiled.times_s;
        let n = vals.len().min(times.len());
        if n == 0 {
            return cfg.offset;
        }
        if n == 1 || self.compiled.duration_s <= 1e-9 {
            return vals[0] * cfg.scale + cfg.offset;
        }
        let dur = self.compiled.duration_s;
        let t = if self.loop_enabled {
            elapsed_s.max(0.0).rem_euclid(dur)
        } else {
            elapsed_s.clamp(0.0, dur)
        };
        let idx = times.partition_point(|&ts| ts <= t);
        let base = if idx == 0 {
            vals[0]
        } else if idx >= n {
            vals[n - 1]
        } else {
            let i0 = idx - 1;
            match self.interp {
                TrajectoryInterp::Step => vals[i0],
                TrajectoryInterp::Linear => {
                    let i1 = idx;
                    let dt = times[i1] - times[i0];
                    if dt <= 1e-12 {
                        vals[i1]
                    } else {
                        let alpha = ((t - times[i0]) / dt).clamp(0.0, 1.0);
                        vals[i0] + alpha * (vals[i1] - vals[i0])
                    }
                }
            }
        };
        base * cfg.scale + cfg.offset
    }

    pub fn eval_target(&self, elapsed_s: f64) -> Option<f64> {
        let ch = self.compiled.target.as_ref()?;
        Some(self.eval_compiled(ch, &self.target, elapsed_s))
    }

    pub fn eval_velocity_ff(&self, elapsed_s: f64) -> Option<f64> {
        let ch = self.compiled.velocity_ff.as_ref()?;
        Some(self.eval_compiled(ch, &self.velocity_ff, elapsed_s))
    }

    pub fn eval_torque_ff(&self, elapsed_s: f64) -> Option<f64> {
        let ch = self.compiled.torque_ff.as_ref()?;
        Some(self.eval_compiled(ch, &self.torque_ff, elapsed_s))
    }

    pub fn clear(&mut self) {
        self.running = false;
        self.table = None;
        self.compiled = CompiledTrajectory::default();
        self.filters.clear();
        self.target = TrajectoryChannelConfig::default();
        self.velocity_ff = TrajectoryChannelConfig::default();
        self.torque_ff = TrajectoryChannelConfig::default();
        self.time_column = FIXED_RATE_TIME_KEY.into();
        self.compile_generation = self.compile_generation.wrapping_add(1);
    }

    pub(in crate::daemon) fn load_path(
        &mut self,
        path: &Path,
        mode: TrajectoryModeSpec<'_>,
    ) -> Result<(), String> {
        let meta = fs::metadata(path)
            .map_err(|e| format!("无法读取 CSV 文件 ({}): {e}", path.display()))?;
        if !meta.is_file() {
            return Err(format!("所选路径不是文件: {}", path.display()));
        }
        if meta.len() > MAX_CSV_BYTES {
            return Err(format!(
                "CSV 文件过大 ({:.1} MB), 上限为 64 MB",
                meta.len() as f64 / (1024.0 * 1024.0)
            ));
        }
        let bytes =
            fs::read(path).map_err(|e| format!("读取 CSV 文件失败 ({}): {e}", path.display()))?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| "CSV 文件不是有效的 UTF-8 编码文本".to_owned())?;
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("trajectory.csv")
            .to_owned();
        let file_path = Some(path.display().to_string());
        self.load_csv_str(text, file_name, file_path, mode)
    }

    pub(in crate::daemon) fn load_csv_str(
        &mut self,
        text: &str,
        file_name: String,
        file_path: Option<String>,
        mode: TrajectoryModeSpec<'_>,
    ) -> Result<(), String> {
        let parsed = Arc::new(parse_csv_table(text, file_name, file_path)?);
        let mut next_filters = BTreeMap::new();
        for f in &parsed.filters {
            let prev = self
                .filters
                .get(&f.column)
                .map(String::as_str)
                .unwrap_or("");
            let chosen = if !prev.is_empty() && f.options.iter().any(|o| o == prev) {
                prev.to_owned()
            } else if f.required {
                f.options.first().cloned().unwrap_or_default()
            } else {
                String::new()
            };
            next_filters.insert(f.column.clone(), chosen);
        }

        let active_rows = Self::collect_filtered_rows(&parsed, &next_filters);
        let auto_time = Self::auto_pick_time_column(&parsed, &active_rows);

        self.running = false;
        self.table = Some(parsed);
        self.filters = next_filters;
        self.time_column = auto_time;
        self.target = TrajectoryChannelConfig::default();
        self.velocity_ff = TrajectoryChannelConfig::default();
        self.torque_ff = TrajectoryChannelConfig::default();
        self.auto_match_channels(mode);
        self.recompile(mode)
    }

    fn collect_filtered_rows(
        table: &ParsedCsvTable,
        filters: &BTreeMap<String, String>,
    ) -> Vec<usize> {
        if table.filters.is_empty() {
            return (0..table.total_rows).collect();
        }
        let active_predicates: Vec<(&CategoricalFilterSpec, u16)> = table
            .filters
            .iter()
            .filter_map(|f| {
                let sel = filters.get(&f.column).map(String::as_str).unwrap_or("");
                if sel.is_empty() {
                    if f.required { Some((f, 0u16)) } else { None }
                } else {
                    let code = f.options.iter().position(|o| o == sel)? as u16;
                    Some((f, code))
                }
            })
            .collect();
        if active_predicates.is_empty() {
            return (0..table.total_rows).collect();
        }
        (0..table.total_rows)
            .filter(|&r| {
                active_predicates
                    .iter()
                    .all(|(spec, code)| spec.codes[r] == *code)
            })
            .collect()
    }

    fn compute_time_options(table: &ParsedCsvTable, rows: &[usize]) -> Vec<(String, String)> {
        let mut opts = vec![(FIXED_RATE_TIME_KEY.to_owned(), "固定采样率".to_owned())];
        for col in &table.columns {
            if check_rows_monotonic_non_decreasing(col, rows)
                && (col.explicit_time || col.finite_count > 0)
            {
                opts.push((col.name.clone(), col.name.clone()));
            }
        }
        opts
    }

    fn auto_pick_time_column(table: &ParsedCsvTable, rows: &[usize]) -> String {
        for col in &table.columns {
            let lower = col.name.trim().to_ascii_lowercase();
            if col.explicit_time
                && col.wall_clock_s.is_none()
                && col.time_scale_s == Some(1.0)
                && matches!(
                    lower.as_str(),
                    "time_s" | "t_s" | "seconds" | "elapsed_s" | "timestamp_s" | "sec"
                )
                && check_rows_monotonic_non_decreasing(col, rows)
            {
                return col.name.clone();
            }
        }
        for col in &table.columns {
            if col.explicit_time
                && col.wall_clock_s.is_none()
                && col.time_scale_s.is_some_and(|sc| sc < 1.0)
                && check_rows_monotonic_non_decreasing(col, rows)
            {
                return col.name.clone();
            }
        }
        for col in &table.columns {
            if col.explicit_time && check_rows_monotonic_non_decreasing(col, rows) {
                return col.name.clone();
            }
        }
        if table.headerless
            && table.numeric_columns.len() >= 2
            && let Some(&c0) = table.col_by_name.get(&table.numeric_columns[0])
        {
            let col = &table.columns[c0];
            if check_rows_strictly_increasing(col, rows)
                && rows
                    .first()
                    .is_some_and(|&r0| col.numeric[r0].is_finite() && col.numeric[r0] >= 0.0)
            {
                return col.name.clone();
            }
        }
        FIXED_RATE_TIME_KEY.into()
    }

    fn auto_match_channels(&mut self, mode: TrajectoryModeSpec<'_>) {
        let Some(table) = &self.table else {
            return;
        };
        let num_cols = &table.numeric_columns;
        let num_total = num_cols.len();
        let time_col = self.time_column.as_str();

        if self.target.auto_matched {
            let best_target = num_cols
                .iter()
                .enumerate()
                .filter_map(|(rank, c)| {
                    let s = score_target_column(
                        c,
                        mode.target_quantity,
                        mode.effort_unit,
                        table.headerless,
                        rank,
                        num_total,
                        time_col,
                    );
                    (s >= 0).then_some((s, c))
                })
                .max_by_key(|(s, _)| *s)
                .map(|(_, c)| c.clone())
                .unwrap_or_default();
            self.target.column = best_target.clone();
            self.target.unit = if best_target.is_empty() {
                canonical_unit_label(mode.target_unit, mode.target_quantity, mode.target_unit)
            } else {
                detect_column_unit(&best_target, mode.target_quantity, mode.target_unit)
            };
        } else {
            self.target.unit =
                canonical_unit_label(&self.target.unit, mode.target_quantity, mode.target_unit);
        }

        if self.velocity_ff.auto_matched {
            let best_vel = if mode.has_vel_ff {
                num_cols
                    .iter()
                    .filter_map(|c| {
                        let s = score_velocity_ff_column(c, time_col, &self.target.column);
                        (s >= 0).then_some((s, c))
                    })
                    .max_by_key(|(s, _)| *s)
                    .map(|(_, c)| c.clone())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            self.velocity_ff.column = best_vel.clone();
            self.velocity_ff.unit = if best_vel.is_empty() {
                "rad/s".into()
            } else {
                detect_column_unit(&best_vel, MotionQuantity::Velocity, "rad/s")
            };
        } else {
            self.velocity_ff.unit =
                canonical_unit_label(&self.velocity_ff.unit, MotionQuantity::Velocity, "rad/s");
        }

        if self.torque_ff.auto_matched {
            let best_trq = if mode.has_trq_ff {
                num_cols
                    .iter()
                    .filter_map(|c| {
                        let s = score_torque_ff_column(
                            c,
                            mode.effort_unit,
                            time_col,
                            &self.target.column,
                            &self.velocity_ff.column,
                        );
                        (s >= 0).then_some((s, c))
                    })
                    .max_by_key(|(s, _)| *s)
                    .map(|(_, c)| c.clone())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            self.torque_ff.column = best_trq.clone();
            self.torque_ff.unit = if best_trq.is_empty() {
                canonical_unit_label(mode.effort_unit, MotionQuantity::Effort, mode.effort_unit)
            } else {
                detect_column_unit(&best_trq, MotionQuantity::Effort, mode.effort_unit)
            };
        } else {
            self.torque_ff.unit = canonical_unit_label(
                &self.torque_ff.unit,
                MotionQuantity::Effort,
                mode.effort_unit,
            );
        }
    }

    pub(in crate::daemon) fn sync_for_mode(&mut self, mode: TrajectoryModeSpec<'_>) {
        let sig = (
            quantity_tag(mode.target_quantity).to_owned(),
            mode.target_unit.to_owned(),
            mode.effort_unit.to_owned(),
            mode.has_vel_ff,
            mode.has_trq_ff,
        );
        if self.table.is_none() || self.mode_signature == sig {
            self.mode_signature = sig;
            return;
        }
        self.auto_match_channels(mode);
        let _ = self.recompile(mode);
    }

    pub(in crate::daemon) fn recompile(
        &mut self,
        mode: TrajectoryModeSpec<'_>,
    ) -> Result<(), String> {
        self.mode_signature = (
            quantity_tag(mode.target_quantity).to_owned(),
            mode.target_unit.to_owned(),
            mode.effort_unit.to_owned(),
            mode.has_vel_ff,
            mode.has_trq_ff,
        );
        let Some(table) = self.table.clone() else {
            self.compiled = CompiledTrajectory::default();
            self.compile_generation = self.compile_generation.wrapping_add(1);
            return Ok(());
        };

        let filtered_rows = Self::collect_filtered_rows(&table, &self.filters);
        if filtered_rows.is_empty() {
            return Err("所选筛选条件下没有任何数据行".into());
        }
        let time_options = Self::compute_time_options(&table, &filtered_rows);
        if self.time_column != FIXED_RATE_TIME_KEY
            && !time_options.iter().any(|(k, _)| k == &self.time_column)
        {
            self.time_column = Self::auto_pick_time_column(&table, &filtered_rows);
        }

        let (kept_rows, times_s) = extract_time_series(
            &table,
            &filtered_rows,
            &self.time_column,
            self.sample_rate_hz,
        )?;
        let point_count = times_s.len();
        let duration_s = times_s.last().copied().unwrap_or(0.0);
        let estimated_rate_hz = if self.time_column == FIXED_RATE_TIME_KEY {
            self.sample_rate_hz
        } else if duration_s > 1e-9 && point_count > 1 {
            ((point_count - 1) as f64) / duration_s
        } else {
            0.0
        };

        let build_ch = |cfg: &TrajectoryChannelConfig,
                        q: MotionQuantity,
                        native_u: &str|
         -> Option<CompiledChannel> {
            if cfg.column.is_empty() {
                return None;
            }
            let &idx = table.col_by_name.get(&cfg.column)?;
            let factor = unit_conversion_factor(&cfg.unit, native_u, q);
            compile_channel_series(&table.columns[idx], &kept_rows, &times_s, factor)
        };

        let target = build_ch(&self.target, mode.target_quantity, mode.target_unit);
        let velocity_ff = build_ch(&self.velocity_ff, MotionQuantity::Velocity, "rad/s");
        let torque_ff = build_ch(&self.torque_ff, MotionQuantity::Effort, mode.effort_unit);

        self.compiled = CompiledTrajectory {
            times_s,
            point_count,
            duration_s,
            estimated_rate_hz,
            time_options,
            target,
            velocity_ff,
            torque_ff,
        };
        self.compile_generation = self.compile_generation.wrapping_add(1);
        Ok(())
    }

    pub(in crate::daemon) fn update_from_json(
        &mut self,
        params: &Value,
        mode: TrajectoryModeSpec<'_>,
    ) -> Result<(), String> {
        let prev_snapshot = self.clone();
        let mut needs_recompile = false;

        if let Some(loop_v) = params.get("loopEnabled").and_then(Value::as_bool) {
            self.loop_enabled = loop_v;
        }
        if let Some(interp_s) = params.get("interp").and_then(Value::as_str) {
            self.interp = TrajectoryInterp::parse(interp_s);
        }

        let structural_edit = params.get("timeColumn").is_some()
            || params.get("sampleRateHz").is_some()
            || params.get("filter").is_some()
            || params
                .get("patch")
                .and_then(Value::as_object)
                .is_some_and(|p| p.contains_key("column") || p.contains_key("unit"));
        if self.running && structural_edit {
            return Err("轨迹正在下发中, 请先停止下发后再修改列映射或时间轴配置".into());
        }

        if let Some(tc) = params.get("timeColumn").and_then(Value::as_str) {
            let next = if tc.trim().is_empty() {
                FIXED_RATE_TIME_KEY.to_owned()
            } else {
                tc.trim().to_owned()
            };
            if self.time_column != next {
                self.time_column = next;
                needs_recompile = true;
            }
        }
        if let Some(hz) = params.get("sampleRateHz").and_then(as_f64) {
            let clamped = hz.clamp(1.0, 50_000.0);
            if (self.sample_rate_hz - clamped).abs() > 1e-9 {
                self.sample_rate_hz = clamped;
                if self.time_column == FIXED_RATE_TIME_KEY {
                    needs_recompile = true;
                }
            }
        }
        if let Some(f_obj) = params.get("filter").and_then(Value::as_object)
            && let Some(col) = f_obj.get("column").and_then(Value::as_str)
            && let Some(val) = f_obj.get("value").and_then(Value::as_str)
            && let Some(table) = &self.table
            && let Some(spec) = table.filters.iter().find(|s| s.column == col)
        {
            if val.is_empty() && spec.required {
                return Err(format!("筛选列 {col} 包含多组交错轨迹, 必须选择具体项"));
            }
            if !val.is_empty() && !spec.options.iter().any(|o| o == val) {
                return Err(format!("筛选列 {col} 中不存在选项: {val}"));
            }
            self.filters.insert(col.to_owned(), val.to_owned());
            needs_recompile = true;
        }

        if let Some(ch_name) = params.get("channel").and_then(Value::as_str)
            && let Some(patch) = params.get("patch").and_then(Value::as_object)
        {
            let (cfg, q, native_u) = match ch_name {
                "target" => (&mut self.target, mode.target_quantity, mode.target_unit),
                "velocityFf" | "velocity_ff" => {
                    (&mut self.velocity_ff, MotionQuantity::Velocity, "rad/s")
                }
                "torqueFf" | "torque_ff" => (
                    &mut self.torque_ff,
                    MotionQuantity::Effort,
                    mode.effort_unit,
                ),
                other => return Err(format!("未知轨迹通道: {other}")),
            };
            if let Some(col) = patch.get("column").and_then(Value::as_str) {
                let trimmed = col.trim();
                if !trimmed.is_empty()
                    && let Some(table) = &self.table
                    && !table.numeric_columns.iter().any(|c| c == trimmed)
                {
                    return Err(format!("CSV 中不存在数值列: {trimmed}"));
                }
                cfg.column = trimmed.to_owned();
                cfg.auto_matched = false;
                if patch.get("unit").is_none() {
                    cfg.unit = if trimmed.is_empty() {
                        canonical_unit_label(native_u, q, native_u)
                    } else {
                        detect_column_unit(trimmed, q, native_u)
                    };
                }
                needs_recompile = true;
            }
            if let Some(u) = patch.get("unit").and_then(Value::as_str) {
                let next_u = canonical_unit_label(u, q, native_u);
                if cfg.unit != next_u {
                    cfg.unit = next_u;
                    cfg.auto_matched = false;
                    needs_recompile = true;
                }
            }
            if let Some(sc) = patch.get("scale").and_then(as_f64) {
                cfg.scale = sc.clamp(-100_000.0, 100_000.0);
            }
            if let Some(off) = patch.get("offset").and_then(as_f64) {
                cfg.offset = off.clamp(-1_000_000.0, 1_000_000.0);
            }
        }

        if let Some(ch_map) = params.get("channels").and_then(Value::as_object) {
            for (ch_name, ch_val) in ch_map {
                let Some(patch) = ch_val.as_object() else {
                    continue;
                };
                let cfg = match ch_name.as_str() {
                    "target" => &mut self.target,
                    "velocityFf" | "velocity_ff" => &mut self.velocity_ff,
                    "torqueFf" | "torque_ff" => &mut self.torque_ff,
                    _ => continue,
                };
                if let Some(sc) = patch.get("scale").and_then(as_f64) {
                    cfg.scale = sc.clamp(-100_000.0, 100_000.0);
                }
                if let Some(off) = patch.get("offset").and_then(as_f64) {
                    cfg.offset = off.clamp(-1_000_000.0, 1_000_000.0);
                }
            }
        }

        if needs_recompile && let Err(e) = self.recompile(mode) {
            *self = prev_snapshot;
            return Err(e);
        }
        self.compile_generation = self.compile_generation.wrapping_add(1);
        Ok(())
    }

    pub fn to_prefs(&self) -> TrajectoryPrefs {
        TrajectoryPrefs {
            file_path: self.table.as_ref().and_then(|t| t.file_path.clone()),
            time_column: Some(self.time_column.clone()),
            sample_rate_hz: Some(self.sample_rate_hz),
            loop_enabled: Some(self.loop_enabled),
            interp: Some(self.interp),
            filters: self.filters.clone(),
            target: Some(self.target.clone()),
            velocity_ff: Some(self.velocity_ff.clone()),
            torque_ff: Some(self.torque_ff.clone()),
        }
    }

    pub(in crate::daemon) fn apply_prefs(
        &mut self,
        prefs: &TrajectoryPrefs,
        mode: TrajectoryModeSpec<'_>,
    ) {
        self.running = false;
        if let Some(hz) = prefs.sample_rate_hz.filter(|v| v.is_finite() && *v > 0.0) {
            self.sample_rate_hz = hz.clamp(1.0, 50_000.0);
        }
        if let Some(lp) = prefs.loop_enabled {
            self.loop_enabled = lp;
        }
        if let Some(ip) = prefs.interp {
            self.interp = ip;
        }
        if let Some(fp) = prefs.file_path.as_deref().filter(|s| !s.trim().is_empty()) {
            let p = Path::new(fp);
            if p.is_file() && self.load_path(p, mode).is_ok() {
                if let Some(table) = &self.table {
                    for spec in &table.filters {
                        if let Some(saved_v) = prefs.filters.get(&spec.column) {
                            let valid = if saved_v.is_empty() {
                                !spec.required
                            } else {
                                spec.options.iter().any(|o| o == saved_v)
                            };
                            if valid {
                                self.filters.insert(spec.column.clone(), saved_v.clone());
                            }
                        }
                    }
                    if let Some(tc) = prefs.time_column.as_deref()
                        && (tc == FIXED_RATE_TIME_KEY || table.col_by_name.contains_key(tc))
                    {
                        self.time_column = tc.to_owned();
                    }
                    let restore_ch = |dst: &mut TrajectoryChannelConfig,
                                      src: Option<&TrajectoryChannelConfig>,
                                      q: MotionQuantity,
                                      native_u: &str| {
                        let Some(s) = src else {
                            return;
                        };
                        if s.column.is_empty()
                            || table.numeric_columns.iter().any(|c| c == &s.column)
                        {
                            dst.column = s.column.clone();
                            dst.unit = canonical_unit_label(&s.unit, q, native_u);
                            if s.scale.is_finite() {
                                dst.scale = s.scale.clamp(-100_000.0, 100_000.0);
                            }
                            if s.offset.is_finite() {
                                dst.offset = s.offset.clamp(-1_000_000.0, 1_000_000.0);
                            }
                            dst.auto_matched = s.auto_matched;
                        }
                    };
                    restore_ch(
                        &mut self.target,
                        prefs.target.as_ref(),
                        mode.target_quantity,
                        mode.target_unit,
                    );
                    restore_ch(
                        &mut self.velocity_ff,
                        prefs.velocity_ff.as_ref(),
                        MotionQuantity::Velocity,
                        "rad/s",
                    );
                    restore_ch(
                        &mut self.torque_ff,
                        prefs.torque_ff.as_ref(),
                        MotionQuantity::Effort,
                        mode.effort_unit,
                    );
                }
                if self.recompile(mode).is_err() {
                    let _ = self.load_path(p, mode);
                }
            }
        }
    }

    pub fn hash_into(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.running.hash(h);
        self.compile_generation.hash(h);
        self.time_column.hash(h);
        self.sample_rate_hz.to_bits().hash(h);
        self.loop_enabled.hash(h);
        self.interp.hash(h);
        for (k, v) in &self.filters {
            k.hash(h);
            v.hash(h);
        }
        self.target.hash_into(h);
        self.velocity_ff.hash_into(h);
        self.torque_ff.hash_into(h);
    }

    pub fn to_fast_json(&self) -> Value {
        json!({
            "running": self.running,
            "loaded": self.is_loaded(),
            "elapsedS": self.elapsed_s(),
            "durationS": self.compiled.duration_s,
            "loopEnabled": self.loop_enabled
        })
    }

    pub(in crate::daemon) fn to_full_json(&self, mode: TrajectoryModeSpec<'_>) -> Value {
        let Some(table) = &self.table else {
            return json!({
                "running": false,
                "loaded": false,
                "fileName": "",
                "filePath": "",
                "totalRows": 0,
                "pointCount": 0,
                "durationS": 0.0,
                "estimatedRateHz": 0.0,
                "elapsedS": 0.0,
                "timeColumn": self.time_column,
                "timeOptions": [{"value": FIXED_RATE_TIME_KEY, "label": "固定采样率"}],
                "sampleRateHz": self.sample_rate_hz,
                "loopEnabled": self.loop_enabled,
                "interp": self.interp.as_str(),
                "filters": [],
                "numericColumns": [],
                "channels": {
                    "target": channel_json(&self.target, None, mode.target_quantity, mode.target_unit),
                    "velocityFf": channel_json(&self.velocity_ff, None, MotionQuantity::Velocity, "rad/s"),
                    "torqueFf": channel_json(&self.torque_ff, None, MotionQuantity::Effort, mode.effort_unit)
                }
            });
        };

        let time_opts: Vec<Value> = self
            .compiled
            .time_options
            .iter()
            .map(|(v, l)| json!({"value": v, "label": l}))
            .collect();

        let filters_json: Vec<Value> = table
            .filters
            .iter()
            .map(|f| {
                let mut opts = Vec::with_capacity(f.options.len() + usize::from(!f.required));
                if !f.required {
                    opts.push(json!({"value": "", "label": "全部"}));
                }
                for item in &f.options {
                    opts.push(json!({"value": item, "label": item}));
                }
                let cur = self.filters.get(&f.column).cloned().unwrap_or_else(|| {
                    if f.required {
                        f.options.first().cloned().unwrap_or_default()
                    } else {
                        String::new()
                    }
                });
                json!({
                    "column": f.column,
                    "value": cur,
                    "required": f.required,
                    "options": opts
                })
            })
            .collect();

        json!({
            "running": self.running,
            "loaded": self.compiled.point_count > 0,
            "fileName": table.file_name,
            "filePath": table.file_path.as_deref().unwrap_or(""),
            "totalRows": table.total_rows,
            "pointCount": self.compiled.point_count,
            "durationS": self.compiled.duration_s,
            "estimatedRateHz": self.compiled.estimated_rate_hz,
            "elapsedS": self.elapsed_s(),
            "timeColumn": self.time_column,
            "timeOptions": time_opts,
            "sampleRateHz": self.sample_rate_hz,
            "loopEnabled": self.loop_enabled,
            "interp": self.interp.as_str(),
            "filters": filters_json,
            "numericColumns": table.numeric_columns,
            "channels": {
                "target": channel_json(
                    &self.target,
                    self.compiled.target.as_ref(),
                    mode.target_quantity,
                    mode.target_unit
                ),
                "velocityFf": channel_json(
                    &self.velocity_ff,
                    self.compiled.velocity_ff.as_ref(),
                    MotionQuantity::Velocity,
                    "rad/s"
                ),
                "torqueFf": channel_json(
                    &self.torque_ff,
                    self.compiled.torque_ff.as_ref(),
                    MotionQuantity::Effort,
                    mode.effort_unit
                )
            }
        })
    }
}

fn channel_json(
    cfg: &TrajectoryChannelConfig,
    compiled: Option<&CompiledChannel>,
    quantity: MotionQuantity,
    native_unit: &str,
) -> Value {
    let unit_opts = unit_options_for(quantity, native_unit);
    let unit = canonical_unit_label(&cfg.unit, quantity, native_unit);
    let (enabled, min_v, max_v, preview) = if let Some(comp) = compiled {
        (
            true,
            Value::from(comp.min_native),
            Value::from(comp.max_native),
            json!(comp.preview),
        )
    } else {
        (false, Value::Null, Value::Null, json!([]))
    };
    json!({
        "enabled": enabled,
        "column": cfg.column,
        "unit": unit,
        "unitOptions": unit_opts,
        "scale": cfg.scale,
        "offset": cfg.offset,
        "minNative": min_v,
        "maxNative": max_v,
        "preview": preview
    })
}

impl RtlinkDaemonState {
    pub(in crate::daemon) fn current_trajectory_mode_spec(&self) -> TrajectoryModeSpec<'static> {
        let mode = self.motion_mode();
        let catalog = self.active_motion_catalog();
        let (raw_unit, _) = catalog.target(mode);
        let quantity = catalog.target_quantity(mode);
        let (has_vel_ff, has_trq_ff) = catalog.feedforward(mode);
        let target_unit: &'static str = match raw_unit {
            "rad" => "rad",
            "deg" => "deg",
            "round" => "round",
            "rad/s" => "rad/s",
            "deg/s" => "deg/s",
            "rpm" => "rpm",
            "A" => "A",
            "mA" => "mA",
            "N·m" | "Nm" | "N.m" => "N·m",
            "%" => "%",
            "" => match quantity {
                MotionQuantity::Position => "rad",
                MotionQuantity::Velocity => "rad/s",
                MotionQuantity::Effort => match catalog.effort_unit.as_str() {
                    "N·m" | "Nm" | "N.m" => "N·m",
                    "mA" => "mA",
                    _ => "A",
                },
                MotionQuantity::Other => "",
            },
            _ => "",
        };
        let effort_unit: &'static str = match catalog.effort_unit.as_str() {
            "N·m" | "Nm" | "N.m" => "N·m",
            "mA" => "mA",
            _ => "A",
        };
        TrajectoryModeSpec {
            target_quantity: quantity,
            target_unit,
            effort_unit,
            has_vel_ff,
            has_trq_ff,
        }
    }

    pub(in crate::daemon) fn sync_trajectory_for_mode(&mut self) {
        let spec = self.current_trajectory_mode_spec();
        self.trajectory.sync_for_mode(spec);
    }

    pub(in crate::daemon) fn capture_trajectory_offset(
        &mut self,
        params: &Value,
    ) -> Result<Value, String> {
        if !self.connected {
            return Err("尚未连接设备, 无法读取当前值".into());
        }
        if self.external_device.is_some() {
            return Err("当前设备不支持轨迹激励".into());
        }
        if let Some(req_sid) = params.get("deviceSessionId").filter(|v| !v.is_null())
            && *req_sid != json!(self.device_session.as_ref().map(|s| s.id))
        {
            return Err("设备会话已切换, 未修改轨迹偏置".into());
        }
        if let Some(req_mode) = params.get("expectedMode").filter(|v| !v.is_null())
            && as_f64(req_mode) != Some(self.motion_mode() as f64)
        {
            return Err("控制模式已切换, 未修改轨迹偏置".into());
        }
        if !self.fresh_feedback(Instant::now()) {
            return Err("当前反馈缺失或已超时, 未修改轨迹偏置".into());
        }
        if self.feedback_calibrating() {
            return Err("设备正在校准, 当前反馈无效, 未修改轨迹偏置".into());
        }

        let ch_raw = params["channel"].as_str().unwrap_or("target");
        let canonical = match ch_raw {
            "target" => "target",
            "velocityFf" | "velocity_ff" => "velocityFf",
            "torqueFf" | "torque_ff" => "torqueFf",
            other => return Err(format!("未知轨迹通道: {other}")),
        };
        let spec = self.current_trajectory_mode_spec();
        let (quantity, unit, channel_label) = match canonical {
            "target" => {
                let label = match (spec.target_quantity, spec.target_unit) {
                    (MotionQuantity::Position, _) => "目标位置",
                    (MotionQuantity::Velocity, _) => "目标速度",
                    (MotionQuantity::Effort, "N·m") => "目标力矩",
                    (MotionQuantity::Effort, "A" | "mA") => "目标电流",
                    _ => "目标值",
                };
                (spec.target_quantity, spec.target_unit.to_owned(), label)
            }
            "velocityFf" => {
                if !spec.has_vel_ff {
                    return Err("当前控制模式不支持速度前馈通道".into());
                }
                (MotionQuantity::Velocity, "rad/s".to_owned(), "前馈速度")
            }
            _ => {
                if !spec.has_trq_ff {
                    return Err("当前控制模式不支持力矩/电流前馈通道".into());
                }
                let label = if spec.effort_unit == "N·m" {
                    "前馈力矩"
                } else {
                    "前馈电流"
                };
                (MotionQuantity::Effort, spec.effort_unit.to_owned(), label)
            }
        };

        let (live_value, source, value_label) = self.read_live_command_feedback(quantity, &unit)?;
        if !(live_value as f32).is_finite() {
            return Err("当前反馈数值无效, 未修改轨迹偏置".into());
        }
        let scale_override = params.get("scale").and_then(as_f64);
        let first_scaled_opt = self
            .trajectory
            .first_scaled_native_with_scale(canonical, scale_override);
        let first_scaled = first_scaled_opt.unwrap_or(0.0);
        let offset = round_captured_offset(live_value - first_scaled);
        let formatted_off = format_offset_number(offset);
        let formatted_live = format_offset_number(round_captured_offset(live_value));
        let value_text = if unit.is_empty() {
            formatted_off
        } else {
            format!("{formatted_off} {unit}")
        };
        if params["dryRun"] == true {
            return Ok(json!({
                "ok": true,
                "dryRun": true,
                "channel": canonical,
                "offset": offset,
                "unit": unit,
                "source": source,
                "message": format!("{channel_label} {value_text}")
            }));
        }
        match canonical {
            "target" => self.trajectory.target.offset = offset,
            "velocityFf" => self.trajectory.velocity_ff.offset = offset,
            _ => self.trajectory.torque_ff.offset = offset,
        }
        self.trajectory.compile_generation = self.trajectory.compile_generation.wrapping_add(1);
        self.record_trajectory_prefs();

        let log_msg = if first_scaled_opt.is_some() {
            format!(
                "{channel_label}轨迹起点已对齐{value_label} ({formatted_live} {unit}), 偏置: {value_text}"
            )
        } else {
            format!("{channel_label}轨迹偏置已设为{value_label}: {value_text}")
        };
        self.push_log("info", LogSource::Control, log_msg);
        self.revision += 1;
        Ok(json!({
            "ok": true,
            "channel": canonical,
            "offset": offset,
            "unit": unit,
            "source": source,
            "message": format!("{channel_label} {value_text}"),
            "state": self.build_full_state()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos_mode(effort_unit: &'static str) -> TrajectoryModeSpec<'static> {
        TrajectoryModeSpec {
            target_quantity: MotionQuantity::Position,
            target_unit: "rad",
            effort_unit,
            has_vel_ff: true,
            has_trq_ff: true,
        }
    }

    #[test]
    fn multi_joint_nanosecond_csv_auto_filters_and_converts_units() {
        let csv = "\
system_ns,time,sample_index,phase,joint,q_deg,qd_deg_s,effort_Nm,cmd_q_deg,error_deg,feedback_status
1795698753317468193,21:12:33.317,0,blend,left_shoulder_yaw,-14.6,-0.0,0.25,-18.0,3.4,1
1795698753317468193,21:12:33.317,0,blend,right_wrist_yaw,-5.3,0.0,0.80,-5.0,-0.3,1
1795698753337468193,21:12:33.337,1,motion,left_shoulder_yaw,-9.0,90.0,0.50,0.0,-9.0,1
1795698753337468193,21:12:33.337,1,motion,right_wrist_yaw,0.0,180.0,1.20,10.0,-10.0,1
1795698753357468193,21:12:33.357,2,motion,left_shoulder_yaw,18.0,180.0,0.75,18.0,0.0,1
1795698753357468193,21:12:33.357,2,motion,right_wrist_yaw,15.0,0.0,0.40,20.0,-5.0,1
";
        let mut rt = TrajectoryRuntime::default();
        let mode = pos_mode("N·m");
        rt.load_csv_str(csv, "joints.csv".into(), None, mode)
            .unwrap();

        assert!(rt.is_loaded());
        assert_eq!(rt.time_column, "system_ns");
        assert_eq!(
            rt.filters.get("joint").map(String::as_str),
            Some("left_shoulder_yaw")
        );
        assert_eq!(rt.filters.get("phase").map(String::as_str), Some(""));
        assert_eq!(rt.compiled.point_count, 3);
        assert!((rt.duration_s() - 0.04).abs() < 1e-9);

        assert_eq!(rt.target.column, "cmd_q_deg");
        assert_eq!(rt.target.unit, "deg");
        assert_eq!(rt.velocity_ff.column, "qd_deg_s");
        assert_eq!(rt.velocity_ff.unit, "deg/s");
        assert_eq!(rt.torque_ff.column, "effort_Nm");
        assert_eq!(rt.torque_ff.unit, "N·m");

        let t0 = rt.eval_target(0.0).unwrap();
        let t_mid = rt.eval_target(0.01).unwrap();
        let t_end = rt.eval_target(0.04).unwrap();
        assert!((t0 - (-18.0_f64).to_radians()).abs() < 1e-9);
        assert!((t_mid - (-9.0_f64).to_radians()).abs() < 1e-9);
        assert!((t_end - 18.0_f64.to_radians()).abs() < 1e-9);

        let v_mid = rt.eval_velocity_ff(0.02).unwrap();
        assert!((v_mid - 90.0_f64.to_radians()).abs() < 1e-9);
        assert!((rt.eval_torque_ff(0.02).unwrap() - 0.5).abs() < 1e-9);

        rt.update_from_json(
            &json!({"filter": {"column": "joint", "value": "right_wrist_yaw"}}),
            mode,
        )
        .unwrap();
        assert!((rt.eval_target(0.04).unwrap() - 20.0_f64.to_radians()).abs() < 1e-9);

        rt.update_from_json(
            &json!({"filter": {"column": "phase", "value": "motion"}}),
            mode,
        )
        .unwrap();
        assert_eq!(rt.compiled.point_count, 2);
        assert!((rt.duration_s() - 0.02).abs() < 1e-9);
        assert!((rt.eval_target(0.0).unwrap() - 10.0_f64.to_radians()).abs() < 1e-9);
    }

    #[test]
    fn torque_nm_column_is_not_auto_bound_into_ampere_channel() {
        let csv = "time_s,cmd_q_deg,qd_deg_s,effort_Nm\n0.0,0.0,0.0,1.5\n0.1,10.0,100.0,2.0\n";
        let mut rt = TrajectoryRuntime::default();
        let amp_mode = pos_mode("A");
        rt.load_csv_str(csv, "amp.csv".into(), None, amp_mode)
            .unwrap();
        assert_eq!(rt.target.column, "cmd_q_deg");
        assert_eq!(rt.velocity_ff.column, "qd_deg_s");
        assert_eq!(rt.torque_ff.column, "");
        assert!(rt.eval_torque_ff(0.05).is_none());
    }

    #[test]
    fn fixed_rate_headerless_step_and_loop_playback_work() {
        let csv = "0.0\n2.0\n4.0\n";
        let mut rt = TrajectoryRuntime::default();
        let mode = TrajectoryModeSpec {
            target_quantity: MotionQuantity::Velocity,
            target_unit: "rad/s",
            effort_unit: "A",
            has_vel_ff: false,
            has_trq_ff: false,
        };
        rt.sample_rate_hz = 100.0;
        rt.load_csv_str(csv, "raw.csv".into(), None, mode).unwrap();
        assert_eq!(rt.time_column, FIXED_RATE_TIME_KEY);
        assert_eq!(rt.target.column, "col_1");
        assert!((rt.duration_s() - 0.02).abs() < 1e-9);
        assert!((rt.eval_target(0.005).unwrap() - 1.0).abs() < 1e-9);

        rt.update_from_json(&json!({"interp": "step", "loopEnabled": true}), mode)
            .unwrap();
        assert!((rt.eval_target(0.005).unwrap() - 0.0).abs() < 1e-9);
        assert!((rt.eval_target(0.025).unwrap() - 0.0).abs() < 1e-9);
        assert!((rt.eval_target(0.035).unwrap() - 2.0).abs() < 1e-9);
    }

    fn trajectory_daemon_fixture() -> RtlinkDaemonState {
        let mut state = RtlinkDaemonState::initialize(None, None);
        let mut profile = DeviceProfile::default();
        profile.panels.push(json!({"widgets":[{"bind":"rxpdo.mode","options":[
            {"value":8,"quantity":"position","unit":"rad","velocityFeedforward":true,"effortFeedforward":true},
            {"value":9,"quantity":"velocity","unit":"rad/s","velocityFeedforward":false,"effortFeedforward":true}
        ]}]}));
        state.apply_profile(profile, None);
        state.connected = true;
        state.rxpdo_values.insert("mode".into(), json!(8));
        state.rxpdo_values.insert("controlword".into(), json!(15));
        state
            .txpdo_values
            .insert("statusword".into(), f64::from(0x0027_u16));
        state
            .txpdo_values
            .insert("output_position_rad".into(), 0.50);
        state
            .txpdo_values
            .insert("output_velocity_rad_s".into(), 0.0);
        state.txpdo_values.insert("iq_a".into(), 0.0);
        state.txpdo_values.insert("valid_flags".into(), 239.0);
        state.observe_motion_feedback(Instant::now(), Some(1));
        state
    }

    #[test]
    fn daemon_actions_align_start_offset_and_complete_single_shot() {
        let mut state = trajectory_daemon_fixture();
        let csv = "time_s,cmd_q_deg,qd_deg_s\n0.0,-18.0,0.0\n0.05,0.0,180.0\n0.10,18.0,0.0\n";
        actions::execute_state_action(
            &mut state,
            "trajectory.load",
            &json!({"name": "demo.csv", "csvText": csv}),
        )
        .unwrap();

        actions::execute_state_action(
            &mut state,
            "trajectory.capture_offset",
            &json!({"channel": "target"}),
        )
        .unwrap();
        let start_cmd = state.trajectory.eval_target(0.0).unwrap();
        assert!((start_cmd - 0.50).abs() < 1e-3);

        actions::execute_state_action(&mut state, "trajectory.toggle", &json!({"running": true}))
            .unwrap();
        assert!(state.trajectory.running);

        let (eff_t, eff_v, _) = state.compute_effective_motion_commands(0x0027, 0.0);
        assert!((eff_t - 0.50).abs() < 0.05);
        assert!(eff_v >= 0.0);

        let finish_at = state.trajectory.started + Duration::from_millis(150);
        state.finish_single_shot_trajectory_if_done(finish_at);
        assert!(!state.trajectory.running);
        let expected_final = 0.50 + 36.0_f64.to_radians();
        let latched = state
            .rxpdo_values
            .get("target")
            .and_then(as_f64)
            .unwrap_or(0.0);
        assert!((latched - expected_final).abs() < 1e-3);
        assert_eq!(
            state.rxpdo_values.get("velocity_ff").and_then(as_f64),
            Some(0.0)
        );
    }

    #[test]
    fn mid_flight_stop_and_mode_switch_update_trajectory_safely() {
        let mut state = trajectory_daemon_fixture();
        let csv = "time_s,cmd_q_deg,qd_deg_s\n0.0,0.0,90.0\n1.0,90.0,180.0\n";
        actions::execute_state_action(
            &mut state,
            "trajectory.load",
            &json!({"name": "move.csv", "csvText": csv}),
        )
        .unwrap();
        assert_eq!(state.trajectory.target.column, "cmd_q_deg");

        actions::execute_state_action(&mut state, "trajectory.toggle", &json!({"running": true}))
            .unwrap();
        state
            .txpdo_values
            .insert("output_position_rad".into(), 0.77);
        state.observe_motion_feedback(Instant::now(), Some(2));
        actions::execute_state_action(&mut state, "trajectory.toggle", &json!({"running": false}))
            .unwrap();
        assert!(!state.trajectory.running);
        let neutral = state
            .rxpdo_values
            .get("target")
            .and_then(as_f64)
            .unwrap_or(0.0);
        assert!((neutral - 0.77).abs() < 1e-6);

        actions::execute_state_action(
            &mut state,
            "pdo.zero",
            &json!({"expectedMode": 8, "deviceSessionId": null, "mode": 9}),
        )
        .unwrap();
        assert_eq!(state.trajectory.target.column, "qd_deg_s");
        assert_eq!(state.trajectory.target.unit, "deg/s");
    }

    #[test]
    fn sample_rainbow_dance_joints_csv_loads_when_present() {
        let sample = Path::new(r"C:\Users\huigang39\Downloads\Rainbow舞蹈数据\joints.csv");
        if !sample.is_file() {
            return;
        }
        let mut rt = TrajectoryRuntime::default();
        let mode = pos_mode("N·m");
        rt.load_path(sample, mode).unwrap();
        assert!(rt.is_loaded());
        assert_eq!(rt.time_column, "system_ns");
        assert_eq!(
            rt.filters.get("joint").map(String::as_str),
            Some("left_shoulder_yaw")
        );
        assert_eq!(rt.compiled.point_count, 8149);
        assert!((rt.duration_s() - 162.9614).abs() < 0.01);
        assert_eq!(rt.target.column, "cmd_q_deg");
        assert_eq!(rt.velocity_ff.column, "qd_deg_s");
        assert_eq!(rt.torque_ff.column, "effort_Nm");
        assert!(rt.eval_target(30.0).is_some_and(f64::is_finite));
        assert!(rt.eval_velocity_ff(30.0).is_some_and(f64::is_finite));
        assert!(rt.eval_torque_ff(30.0).is_some_and(f64::is_finite));
    }
}
