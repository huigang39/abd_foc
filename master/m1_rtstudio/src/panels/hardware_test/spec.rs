use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const DEFAULT_CATALOG_JSON: &str =
    include_str!("../../../../shared/catalog/hardware_tests.json");

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum TestSuiteKind {
    #[default]
    Release,
    Characteristic,
    #[serde(alias = "sample")]
    Factory,
}

impl TestSuiteKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Characteristic => "characteristic",
            Self::Factory => "factory",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "characteristic" => Self::Characteristic,
            "factory" | "sample" => Self::Factory,
            _ => Self::Release,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Release => "发版测试",
            Self::Characteristic => "特性测试",
            Self::Factory => "出厂测试",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestMode {
    Auto,
    Manual,
}

impl TestMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "自动",
            Self::Manual => "人工",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadRigMode {
    None,
    #[default]
    DualMotor,
    LockedRotor,
    ModbusDyno,
    ExternalManual,
}

impl LoadRigMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::DualMotor => "dual_motor",
            Self::LockedRotor => "locked_rotor",
            Self::ModbusDyno => "modbus_dyno",
            Self::ExternalManual => "external_manual",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "none" => Self::None,
            "locked_rotor" => Self::LockedRotor,
            "modbus_dyno" => Self::ModbusDyno,
            "external_manual" => Self::ExternalManual,
            _ => Self::DualMotor,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionDriveTransport {
    #[default]
    Virtual,
    DaemonRpc,
    TwincatAds,
}

impl CompanionDriveTransport {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Virtual => "virtual",
            Self::DaemonRpc => "daemon_rpc",
            Self::TwincatAds => "twincat_ads",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "daemon_rpc" => Self::DaemonRpc,
            "twincat_ads" | "ads" | "ts1000" => Self::TwincatAds,
            _ => Self::Virtual,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TorqueSourceKind {
    #[default]
    Builtin,
    Dyn200Modbus,
    ExternalSensor,
    TwincatAds,
}

impl TorqueSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::Dyn200Modbus => "dyn200_modbus",
            Self::ExternalSensor => "external_sensor",
            Self::TwincatAds => "twincat_ads",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "dyn200_modbus" => Self::Dyn200Modbus,
            "external_sensor" => Self::ExternalSensor,
            "twincat_ads" | "ads" | "ts1000" => Self::TwincatAds,
            _ => Self::Builtin,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerSourceKind {
    #[default]
    BoardEstimate,
    ModbusMeter,
}

impl PowerSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BoardEstimate => "board_estimate",
            Self::ModbusMeter => "modbus_meter",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "modbus_meter" => Self::ModbusMeter,
            _ => Self::BoardEstimate,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchPreset {
    Dyn200Powder,
    #[default]
    AndDualMotor,
    ZhifangDualMotor,
}

impl BenchPreset {
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "dyn200_powder" => Self::Dyn200Powder,
            "zhifang_dual_motor" => Self::ZhifangDualMotor,
            _ => Self::AndDualMotor,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dyn200Powder => "DYN200 磁粉台架",
            Self::AndDualMotor => "AND 对拖台架",
            Self::ZhifangDualMotor => "志方对拖台架",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchInterfaceKind {
    #[default]
    None,
    Serial,
    Can,
    Ethernet,
    TwincatAds,
}

impl BenchInterfaceKind {
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "serial" => Self::Serial,
            "can" => Self::Can,
            "ethernet" => Self::Ethernet,
            "twincat_ads" | "ads" | "ts1000" => Self::TwincatAds,
            _ => Self::None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "未接入",
            Self::Serial => "串口",
            Self::Can => "CAN",
            Self::Ethernet => "以太网",
            Self::TwincatAds => "TwinCAT ADS",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchRigConfig {
    #[serde(default)]
    pub preset: BenchPreset,
    #[serde(default)]
    pub control_interface: BenchInterfaceKind,
    #[serde(default)]
    pub control_endpoint: String,
    #[serde(default = "default_ads_net_id")]
    pub ads_net_id: String,
    #[serde(default = "default_ads_port")]
    pub ads_port: u16,
    #[serde(default)]
    pub load_mode: LoadRigMode,
    #[serde(default)]
    pub companion_transport: CompanionDriveTransport,
    #[serde(default = "default_companion_endpoint")]
    pub companion_endpoint: String,
    #[serde(default = "default_neg_one")]
    pub companion_torque_sign: f64,
    #[serde(default)]
    pub dyno_port: String,
    #[serde(default = "default_dyno_baud")]
    pub dyno_baud: u32,
    #[serde(default = "default_slave_one")]
    pub dyno_slave_addr: u8,
    #[serde(default)]
    pub dyno_reg_setpoint: u16,
    #[serde(default = "default_dyno_scale")]
    pub dyno_scale_per_nm: f64,
    #[serde(default)]
    pub torque_source: TorqueSourceKind,
    #[serde(default)]
    pub torque_port: String,
    #[serde(default = "default_torque_baud")]
    pub torque_baud: u32,
    #[serde(default = "default_slave_one")]
    pub torque_slave_addr: u8,
    #[serde(default = "default_torque_protocol")]
    pub torque_protocol: String,
    #[serde(default = "default_pos_one")]
    pub torque_sign: f64,
    #[serde(default)]
    pub power_source: PowerSourceKind,
    #[serde(default)]
    pub power_port: String,
    #[serde(default = "default_power_baud")]
    pub power_baud: u32,
    #[serde(default = "default_slave_two")]
    pub power_slave_addr: u8,
}

fn default_companion_endpoint() -> String {
    "127.0.0.1:19812".into()
}
fn default_ads_net_id() -> String {
    "192.168.2.100.1.1".into()
}
fn default_ads_port() -> u16 {
    801
}
fn default_neg_one() -> f64 {
    -1.0
}
fn default_pos_one() -> f64 {
    1.0
}
fn default_dyno_baud() -> u32 {
    19_200
}
fn default_torque_baud() -> u32 {
    38_400
}
fn default_power_baud() -> u32 {
    9_600
}
fn default_slave_one() -> u8 {
    1
}
fn default_slave_two() -> u8 {
    2
}
fn default_dyno_scale() -> f64 {
    100.0
}
fn default_torque_protocol() -> String {
    "modbus".into()
}

impl Default for BenchRigConfig {
    fn default() -> Self {
        Self {
            preset: BenchPreset::AndDualMotor,
            control_interface: BenchInterfaceKind::None,
            control_endpoint: String::new(),
            ads_net_id: default_ads_net_id(),
            ads_port: default_ads_port(),
            load_mode: LoadRigMode::DualMotor,
            companion_transport: CompanionDriveTransport::Virtual,
            companion_endpoint: default_companion_endpoint(),
            companion_torque_sign: default_neg_one(),
            dyno_port: String::new(),
            dyno_baud: default_dyno_baud(),
            dyno_slave_addr: default_slave_one(),
            dyno_reg_setpoint: 0,
            dyno_scale_per_nm: default_dyno_scale(),
            torque_source: TorqueSourceKind::Builtin,
            torque_port: String::new(),
            torque_baud: default_torque_baud(),
            torque_slave_addr: default_slave_one(),
            torque_protocol: default_torque_protocol(),
            torque_sign: default_pos_one(),
            power_source: PowerSourceKind::BoardEstimate,
            power_port: String::new(),
            power_baud: default_power_baud(),
            power_slave_addr: default_slave_two(),
        }
    }
}

impl BenchRigConfig {
    pub fn apply_preset(&mut self, preset: BenchPreset) {
        self.preset = preset;
        if preset == BenchPreset::ZhifangDualMotor {
            self.control_interface = BenchInterfaceKind::TwincatAds;
        } else if self.control_interface == BenchInterfaceKind::TwincatAds {
            self.control_interface = BenchInterfaceKind::None;
        }
        self.sync_control_binding();
    }

    pub fn set_control_interface(&mut self, iface: BenchInterfaceKind) {
        self.control_interface = iface;
        self.sync_control_binding();
    }

    pub fn set_control_endpoint(&mut self, endpoint: String) {
        self.control_endpoint = endpoint;
        self.sync_control_binding();
    }

    pub fn sync_control_binding(&mut self) {
        let ep = self.control_endpoint.trim().to_owned();
        match self.control_interface {
            BenchInterfaceKind::None => {
                self.load_mode = LoadRigMode::DualMotor;
                self.companion_transport = CompanionDriveTransport::Virtual;
                self.torque_source = TorqueSourceKind::Builtin;
                self.power_source = PowerSourceKind::BoardEstimate;
            }
            BenchInterfaceKind::Serial => match self.preset {
                BenchPreset::Dyn200Powder => {
                    self.load_mode = LoadRigMode::ModbusDyno;
                    self.dyno_port = ep.clone();
                    self.torque_source = TorqueSourceKind::Dyn200Modbus;
                    self.torque_port = ep;
                    self.power_source = PowerSourceKind::BoardEstimate;
                }
                BenchPreset::AndDualMotor => {
                    self.load_mode = LoadRigMode::DualMotor;
                    self.companion_transport = CompanionDriveTransport::Virtual;
                    self.torque_source = TorqueSourceKind::ExternalSensor;
                    self.torque_port = ep;
                    self.power_source = PowerSourceKind::BoardEstimate;
                }
                BenchPreset::ZhifangDualMotor => {
                    self.load_mode = LoadRigMode::DualMotor;
                    self.companion_transport = CompanionDriveTransport::TwincatAds;
                    self.torque_source = TorqueSourceKind::TwincatAds;
                    self.power_source = PowerSourceKind::BoardEstimate;
                }
            },
            BenchInterfaceKind::TwincatAds => {
                self.load_mode = LoadRigMode::DualMotor;
                self.companion_transport = CompanionDriveTransport::TwincatAds;
                if !ep.is_empty() {
                    self.ads_net_id = ep;
                }
                self.torque_source = TorqueSourceKind::TwincatAds;
                self.power_source = PowerSourceKind::BoardEstimate;
            }
            BenchInterfaceKind::Can | BenchInterfaceKind::Ethernet => {
                self.load_mode = LoadRigMode::DualMotor;
                self.companion_transport = if ep.is_empty() {
                    CompanionDriveTransport::Virtual
                } else {
                    CompanionDriveTransport::DaemonRpc
                };
                if !ep.is_empty() {
                    self.companion_endpoint = ep;
                }
                self.torque_source = TorqueSourceKind::Builtin;
                self.power_source = PowerSourceKind::BoardEstimate;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacteristicDefaults {
    #[serde(default = "default_vel_ramp_ms")]
    pub vel_ramp_ms: u64,
    #[serde(default = "default_pendulum_max_angle_deg")]
    pub pendulum_max_angle_deg: f64,
    #[serde(default = "default_no_load_steps")]
    pub no_load_speed_steps: usize,
    #[serde(default = "default_speed_step_dwell_ms")]
    pub speed_step_dwell_ms: u64,
    #[serde(default = "default_ripple_window_s")]
    pub ripple_window_s: f64,
    #[serde(default = "default_breakaway_trials")]
    pub breakaway_trials: usize,
    #[serde(default = "default_kt_points")]
    pub kt_point_count: usize,
    #[serde(default = "default_kt_dwell_ms")]
    pub kt_dwell_ms: u64,
    #[serde(default = "default_kt_cooldown_ms")]
    pub kt_cooldown_ms: u64,
    #[serde(default = "default_kt_max_ratio")]
    pub kt_max_current_ratio: f64,
    #[serde(default = "default_tn_speed_steps")]
    pub tn_speed_steps: usize,
    #[serde(default = "default_tn_load_steps")]
    pub tn_load_steps: usize,
    #[serde(default = "default_tn_dwell_ms")]
    pub tn_point_dwell_ms: u64,
    #[serde(default = "default_rated_duration_s")]
    pub rated_duration_s: f64,
    #[serde(default = "default_rated_eq_slope")]
    pub rated_equilibrium_slope_c_per_min: f64,
    #[serde(default = "default_sensor_drift_duration_s")]
    pub sensor_drift_duration_s: f64,
    #[serde(default = "default_peak_ratios")]
    pub peak_overload_ratios: Vec<f64>,
    #[serde(default = "default_peak_pulse_ms")]
    pub peak_pulse_ms: u64,
    #[serde(default = "default_peak_cooldown_ms")]
    pub peak_cooldown_ms: u64,
    #[serde(default = "default_char_max_motor_temp_c")]
    pub max_motor_temp_c: f64,
    #[serde(default = "default_char_max_inv_temp_c")]
    pub max_inverter_temp_c: f64,
    #[serde(default = "default_char_min_bus_v")]
    pub min_bus_voltage_v: f64,
    #[serde(default = "default_ripple_sample_points")]
    pub ripple_sample_points: usize,
    #[serde(default = "default_transient_window_ms")]
    pub transient_window_ms: u64,
    #[serde(default = "default_collision_threshold_pct")]
    pub collision_threshold_pct: f64,
    #[serde(default = "default_bandwidth_max_hz")]
    pub bandwidth_max_hz: f64,
    #[serde(default = "default_bandwidth_points")]
    pub bandwidth_points: usize,
    #[serde(default = "default_bandwidth_dwell_ms")]
    pub bandwidth_dwell_ms: u64,
}

fn default_vel_ramp_ms() -> u64 {
    1800
}
fn default_pendulum_max_angle_deg() -> f64 {
    60.0
}
fn default_no_load_steps() -> usize {
    8
}
fn default_speed_step_dwell_ms() -> u64 {
    2500
}
fn default_ripple_window_s() -> f64 {
    8.0
}
fn default_breakaway_trials() -> usize {
    8
}
fn default_kt_points() -> usize {
    10
}
fn default_kt_dwell_ms() -> u64 {
    1800
}
fn default_kt_cooldown_ms() -> u64 {
    2500
}
fn default_kt_max_ratio() -> f64 {
    1.6
}
fn default_tn_speed_steps() -> usize {
    6
}
fn default_tn_load_steps() -> usize {
    5
}
fn default_tn_dwell_ms() -> u64 {
    1800
}
fn default_rated_duration_s() -> f64 {
    1800.0
}
fn default_rated_eq_slope() -> f64 {
    0.2
}
fn default_sensor_drift_duration_s() -> f64 {
    600.0
}
fn default_peak_ratios() -> Vec<f64> {
    vec![1.0, 1.5, 2.0, 2.5, 3.0]
}
fn default_peak_pulse_ms() -> u64 {
    1500
}
fn default_peak_cooldown_ms() -> u64 {
    4000
}
fn default_char_max_motor_temp_c() -> f64 {
    105.0
}
fn default_char_max_inv_temp_c() -> f64 {
    85.0
}
fn default_char_min_bus_v() -> f64 {
    16.0
}
fn default_ripple_sample_points() -> usize {
    160
}
fn default_transient_window_ms() -> u64 {
    1500
}
fn default_collision_threshold_pct() -> f64 {
    20.0
}
fn default_bandwidth_max_hz() -> f64 {
    120.0
}
fn default_bandwidth_points() -> usize {
    12
}
fn default_bandwidth_dwell_ms() -> u64 {
    1400
}

impl Default for CharacteristicDefaults {
    fn default() -> Self {
        Self {
            vel_ramp_ms: default_vel_ramp_ms(),
            pendulum_max_angle_deg: default_pendulum_max_angle_deg(),
            no_load_speed_steps: default_no_load_steps(),
            speed_step_dwell_ms: default_speed_step_dwell_ms(),
            ripple_window_s: default_ripple_window_s(),
            breakaway_trials: default_breakaway_trials(),
            kt_point_count: default_kt_points(),
            kt_dwell_ms: default_kt_dwell_ms(),
            kt_cooldown_ms: default_kt_cooldown_ms(),
            kt_max_current_ratio: default_kt_max_ratio(),
            tn_speed_steps: default_tn_speed_steps(),
            tn_load_steps: default_tn_load_steps(),
            tn_point_dwell_ms: default_tn_dwell_ms(),
            rated_duration_s: default_rated_duration_s(),
            rated_equilibrium_slope_c_per_min: default_rated_eq_slope(),
            sensor_drift_duration_s: default_sensor_drift_duration_s(),
            peak_overload_ratios: default_peak_ratios(),
            peak_pulse_ms: default_peak_pulse_ms(),
            peak_cooldown_ms: default_peak_cooldown_ms(),
            max_motor_temp_c: default_char_max_motor_temp_c(),
            max_inverter_temp_c: default_char_max_inv_temp_c(),
            min_bus_voltage_v: default_char_min_bus_v(),
            ripple_sample_points: default_ripple_sample_points(),
            transient_window_ms: default_transient_window_ms(),
            collision_threshold_pct: default_collision_threshold_pct(),
            bandwidth_max_hz: default_bandwidth_max_hz(),
            bandwidth_points: default_bandwidth_points(),
            bandwidth_dwell_ms: default_bandwidth_dwell_ms(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacteristicCaseSpec {
    pub id: String,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub stage_title: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub category_title: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub group_title: String,
    pub title: String,
    #[serde(default = "default_group_icon")]
    pub icon: String,
    #[serde(default)]
    pub load_modes: Vec<LoadRigMode>,
    #[serde(default)]
    pub x_label: String,
    #[serde(default)]
    pub x_unit: String,
    #[serde(default)]
    pub y_label: String,
    #[serde(default)]
    pub y_unit: String,
    #[serde(default)]
    pub y2_label: String,
    #[serde(default)]
    pub y2_unit: String,
    #[serde(default)]
    pub supports_writeback: bool,
    #[serde(default)]
    pub writeback_target: Option<String>,
    #[serde(default)]
    pub writeback_label: Option<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub instructions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActuatorNominalSpec {
    pub act_ptr: String,
    pub pole_pairs: u32,
    pub resistance_ohm: f64,
    pub flux_wb: f64,
    pub rated_current_a: f64,
    pub max_current_a: f64,
    pub rated_motor_rpm: f64,
    pub max_motor_rpm: f64,
    pub reducer_ratio: f64,
    pub rated_output_rpm: f64,
    pub max_output_rpm: f64,
    pub rated_output_torque_nm: f64,
    pub max_output_torque_nm: f64,
    pub nominal_kt_motor_nm_per_a: f64,
    pub nominal_kt_out_nm_per_a: f64,
    pub nominal_bus_v: f64,
    pub max_motor_temp_c: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuiteDefaults {
    #[serde(default = "default_sample_hz")]
    pub sample_hz: f64,
    #[serde(default = "default_min_sample_hz")]
    pub min_sample_hz: f64,
    #[serde(default = "default_min_bus_v")]
    pub min_bus_v: f64,
    #[serde(default = "default_max_bus_v")]
    pub max_bus_v: f64,
    #[serde(default = "default_max_bus_ripple_v")]
    pub max_bus_ripple_v: f64,
    #[serde(default = "default_min_temp_c")]
    pub min_temp_c: f64,
    #[serde(default = "default_max_temp_c")]
    pub max_temp_c: f64,
    #[serde(default = "default_max_temp_ripple_c")]
    pub max_temp_ripple_c: f64,
    #[serde(default = "default_max_current_offset_a")]
    pub max_current_offset_a: f64,
    #[serde(default = "default_max_zero_current_rms")]
    pub max_zero_current_rms: f64,
    #[serde(default = "default_max_current_pp_a")]
    pub max_current_pp_a: f64,
    #[serde(default = "default_max_hold_current_rms")]
    pub max_hold_current_rms: f64,
    #[serde(default = "default_max_zero_velocity_rms")]
    pub max_zero_velocity_rms: f64,
    #[serde(default = "default_low_velocity_rad_s")]
    pub low_velocity_rad_s: f64,
    #[serde(default = "default_max_low_velocity_current_a")]
    pub max_low_velocity_current_a: f64,
    #[serde(default = "default_max_encoder_jitter_rad")]
    pub max_encoder_jitter_rad: f64,
    #[serde(default = "default_max_output_encoder_jitter_rad")]
    pub max_output_encoder_jitter_rad: f64,
    #[serde(default = "default_max_reducer_ratio_err_pct")]
    pub max_reducer_ratio_err_pct: f64,
    #[serde(default = "default_max_torque_jitter_nm")]
    pub max_torque_jitter_nm: f64,
    #[serde(default = "default_max_torque_static_abs_nm")]
    pub max_torque_static_abs_nm: f64,
    #[serde(default = "default_max_isr_budget_pct")]
    pub max_isr_budget_pct: f64,
    #[serde(default = "default_max_clock_drift_pct")]
    pub max_clock_drift_pct: f64,
    #[serde(default = "default_max_mode_switch_jump_rad")]
    pub max_mode_switch_jump_rad: f64,
    #[serde(default = "default_min_scope_frames")]
    pub min_scope_frames: u64,
    #[serde(default = "default_sdo_test_key")]
    pub sdo_test_key: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub case_durations_s: BTreeMap<String, f64>,
}

impl SuiteDefaults {
    pub fn duration_for(&self, case_id: &str, fallback_s: f64) -> f64 {
        self.case_durations_s
            .get(case_id)
            .copied()
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(fallback_s)
            .clamp(0.1, 3600.0)
    }
}

fn default_sample_hz() -> f64 {
    200.0
}
fn default_min_sample_hz() -> f64 {
    20.0
}
fn default_min_bus_v() -> f64 {
    18.0
}
fn default_max_bus_v() -> f64 {
    62.0
}
fn default_max_bus_ripple_v() -> f64 {
    1.5
}
fn default_min_temp_c() -> f64 {
    5.0
}
fn default_max_temp_c() -> f64 {
    75.0
}
fn default_max_temp_ripple_c() -> f64 {
    1.5
}
fn default_max_current_offset_a() -> f64 {
    0.15
}
fn default_max_zero_current_rms() -> f64 {
    0.20
}
fn default_max_current_pp_a() -> f64 {
    0.50
}
fn default_max_hold_current_rms() -> f64 {
    1.50
}
fn default_max_zero_velocity_rms() -> f64 {
    0.15
}
fn default_low_velocity_rad_s() -> f64 {
    0.5
}
fn default_max_low_velocity_current_a() -> f64 {
    5.0
}
fn default_max_encoder_jitter_rad() -> f64 {
    0.02
}
fn default_max_output_encoder_jitter_rad() -> f64 {
    0.005
}
fn default_max_reducer_ratio_err_pct() -> f64 {
    5.0
}
fn default_max_torque_jitter_nm() -> f64 {
    0.25
}
fn default_max_torque_static_abs_nm() -> f64 {
    2.0
}
fn default_max_isr_budget_pct() -> f64 {
    75.0
}
fn default_max_clock_drift_pct() -> f64 {
    3.0
}
fn default_max_mode_switch_jump_rad() -> f64 {
    0.02
}
fn default_min_scope_frames() -> u64 {
    10
}
fn default_sdo_test_key() -> String {
    "sdo.3102".into()
}

impl Default for SuiteDefaults {
    fn default() -> Self {
        Self {
            sample_hz: default_sample_hz(),
            min_sample_hz: default_min_sample_hz(),
            min_bus_v: default_min_bus_v(),
            max_bus_v: default_max_bus_v(),
            max_bus_ripple_v: default_max_bus_ripple_v(),
            min_temp_c: default_min_temp_c(),
            max_temp_c: default_max_temp_c(),
            max_temp_ripple_c: default_max_temp_ripple_c(),
            max_current_offset_a: default_max_current_offset_a(),
            max_zero_current_rms: default_max_zero_current_rms(),
            max_current_pp_a: default_max_current_pp_a(),
            max_hold_current_rms: default_max_hold_current_rms(),
            max_zero_velocity_rms: default_max_zero_velocity_rms(),
            low_velocity_rad_s: default_low_velocity_rad_s(),
            max_low_velocity_current_a: default_max_low_velocity_current_a(),
            max_encoder_jitter_rad: default_max_encoder_jitter_rad(),
            max_output_encoder_jitter_rad: default_max_output_encoder_jitter_rad(),
            max_reducer_ratio_err_pct: default_max_reducer_ratio_err_pct(),
            max_torque_jitter_nm: default_max_torque_jitter_nm(),
            max_torque_static_abs_nm: default_max_torque_static_abs_nm(),
            max_isr_budget_pct: default_max_isr_budget_pct(),
            max_clock_drift_pct: default_max_clock_drift_pct(),
            max_mode_switch_jump_rad: default_max_mode_switch_jump_rad(),
            min_scope_frames: default_min_scope_frames(),
            sdo_test_key: default_sdo_test_key(),
            case_durations_s: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestGroupSpec {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub short_title: String,
    #[serde(default = "default_group_icon")]
    pub icon: String,
    #[serde(default)]
    pub optional: bool,
}

fn default_group_icon() -> String {
    "clipboard-check".into()
}

fn default_suites() -> Vec<TestSuiteKind> {
    vec![TestSuiteKind::Release]
}

fn default_true() -> bool {
    true
}

fn default_schema_version() -> u32 {
    2
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigGap {
    pub reason: String,
    pub page_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestCaseSpec {
    pub id: String,
    pub group: String,
    pub title: String,
    #[serde(default = "default_suites")]
    pub suites: Vec<TestSuiteKind>,
    pub mode: TestMode,
    #[serde(default)]
    pub assist: Option<String>,
    #[serde(default = "default_true")]
    pub requires_connected: bool,
    #[serde(default)]
    pub requires_hardware: Vec<String>,
    #[serde(default)]
    pub requires_config: Vec<String>,
    #[serde(default)]
    pub config_page: Option<String>,
    #[serde(default)]
    pub config_hint: Option<String>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default = "default_true")]
    pub sim_case: bool,
    #[serde(default)]
    pub duration_s: Option<f64>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub instructions: Vec<String>,
}

fn has_loaded_project(code: &Value) -> bool {
    code.is_object()
        && (!code["projectName"].is_null()
            || code["configuration"].is_object()
            || code["project"].is_object())
}

fn module_params<'a>(code: &'a Value, module_id: &str) -> &'a Value {
    let inst = &code["configuration"]["instances"][module_id]["parameters"];
    if inst.is_object() {
        return inst;
    }
    &code["project"]["firmware"]["modules"][module_id]["parameters"]
}

fn active_actuator(code: &Value) -> &Value {
    let idx = code["activeActuatorIndex"].as_u64().unwrap_or(0) as usize;
    if let Some(act) = code["configuration"]["catalog"]["actuators"]
        .as_array()
        .and_then(|arr| arr.get(idx).or_else(|| arr.first()))
    {
        return act;
    }
    &code["project"]["actuator"]
}

fn active_actuator_ptr(code: &Value) -> String {
    let idx = code["activeActuatorIndex"].as_u64().unwrap_or(0) as usize;
    if code["configuration"]["catalog"]["actuators"].is_array() {
        return format!("/configuration/catalog/actuators/{idx}");
    }
    "/project/actuator".into()
}

pub fn project_actuator_nominal(code: &Value) -> ActuatorNominalSpec {
    let act = active_actuator(code);
    let motor = &act["motor"];
    let reducer = &act["reducer"];
    let pole_pairs = motor["polePairs"].as_u64().unwrap_or(10).max(1) as u32;
    let resistance_ohm = motor["resistanceOhm"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(0.15);
    let flux_wb = motor["fluxWb"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(0.008);
    let rated_current_a = motor["ratedCurrentA"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(10.0);
    let max_current_a = motor["maxCurrentA"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or((rated_current_a * 2.5).max(rated_current_a + 1.0));
    let rated_motor_rpm = motor["ratedVelocityRpm"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(2500.0);
    let max_motor_rpm = motor["maxVelocityRpm"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or((rated_motor_rpm * 1.5).max(rated_motor_rpm + 100.0));
    let reducer_ratio = reducer["ratio"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(36.0);
    let rated_output_rpm = (rated_motor_rpm / reducer_ratio).max(0.5);
    let max_output_rpm = (max_motor_rpm / reducer_ratio).max(rated_output_rpm);
    let nominal_kt_motor = motor["ratedTorqueNm"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|t| t / rated_current_a)
        .unwrap_or_else(|| (1.5 * f64::from(pole_pairs) * flux_wb).max(0.02));
    let rated_output_torque_nm = reducer["ratedOutputTorqueNm"]
        .as_f64()
        .or_else(|| code["project"]["actuator"]["reducer"]["ratedOutputTorqueNm"].as_f64())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or((nominal_kt_motor * rated_current_a * reducer_ratio * 0.85).max(0.5));
    let max_output_torque_nm = reducer["maxOutputTorqueNm"]
        .as_f64()
        .or_else(|| code["project"]["actuator"]["reducer"]["maxOutputTorqueNm"].as_f64())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or((rated_output_torque_nm * 2.2).max(rated_output_torque_nm));
    let nominal_kt_out = (rated_output_torque_nm / rated_current_a).max(0.01);
    let nominal_bus_v = code["configuration"]["catalog"]["boards"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|b| b["power"]["busVoltageV"].as_f64())
        .or_else(|| code["project"]["board"]["power"]["busVoltageV"].as_f64())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(48.0);
    let max_motor_temp_c = motor["maxTemperatureC"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 30.0)
        .unwrap_or(115.0);

    ActuatorNominalSpec {
        act_ptr: active_actuator_ptr(code),
        pole_pairs,
        resistance_ohm,
        flux_wb,
        rated_current_a,
        max_current_a,
        rated_motor_rpm,
        max_motor_rpm,
        reducer_ratio,
        rated_output_rpm,
        max_output_rpm,
        rated_output_torque_nm,
        max_output_torque_nm,
        nominal_kt_motor_nm_per_a: nominal_kt_motor,
        nominal_kt_out_nm_per_a: nominal_kt_out,
        nominal_bus_v,
        max_motor_temp_c,
    }
}

pub fn project_has_motor_encoder(code: &Value) -> bool {
    if !has_loaded_project(code) {
        return true;
    }
    if let Some(flag) = code["driverDevices"]["hasEncoder"].as_bool() {
        return flag;
    }
    let hw_cap = module_params(code, "hw-drivers")["encoderCapability"].as_str();
    if hw_cap == Some("present") {
        return true;
    }
    if hw_cap == Some("absent") {
        return false;
    }
    if let Some(arr) = code["actuatorSensors"].as_array() {
        return arr.iter().any(|v| v.as_str() == Some("encoder"));
    }
    true
}

pub fn project_has_output_encoder(code: &Value) -> bool {
    if !has_loaded_project(code) {
        return true;
    }
    let hw_cap = module_params(code, "hw-drivers")["outputEncoderCapability"].as_str();
    if hw_cap == Some("present") {
        return true;
    }
    if hw_cap == Some("absent") {
        return false;
    }
    project_has_motor_encoder(code)
}

pub fn project_has_torque_sensor(code: &Value) -> bool {
    if !has_loaded_project(code) {
        return true;
    }
    if let Some(flag) = code["driverDevices"]["hasTorque"].as_bool() {
        return flag;
    }
    let hw_cap = module_params(code, "hw-drivers")["torqueCapability"].as_str();
    if hw_cap == Some("present") {
        return true;
    }
    if hw_cap == Some("absent") {
        return false;
    }
    let act_cap = active_actuator(code)["sensors"]["torqueSensor"]["torqueCapability"].as_str();
    if act_cap == Some("present") {
        return true;
    }
    if let Some(arr) = code["actuatorSensors"].as_array() {
        return arr.iter().any(|v| v.as_str() == Some("torque"));
    }
    false
}

pub fn project_has_motor_ntc(code: &Value) -> bool {
    if !has_loaded_project(code) {
        return true;
    }
    let act = active_actuator(code);
    if let Some(ntc) = act["motor"]["ntcModel"].as_str() {
        let trimmed = ntc.trim();
        return !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("unselected")
            && !trimmed.eq_ignore_ascii_case("none");
    }
    true
}

pub fn project_reducer_ratio(code: &Value) -> Option<f64> {
    active_actuator(code)["reducer"]["ratio"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
}

pub fn project_pole_pairs(code: &Value) -> u32 {
    active_actuator(code)["motor"]["polePairs"]
        .as_u64()
        .unwrap_or(10)
        .max(1) as u32
}

fn project_has_mode(code: &Value, mode_key: &str) -> bool {
    let list = module_params(code, "app-state")["cia402Modes"].as_array();
    match list {
        Some(arr) => arr.iter().any(|v| v.as_str() == Some(mode_key)),
        None => !matches!(mode_key, "if" | "vf"),
    }
}

fn project_has_control_loop(code: &Value, loop_key: &str) -> bool {
    let list = module_params(code, "algo-control")["controlLoops"].as_array();
    match list {
        Some(arr) => arr.iter().any(|v| v.as_str() == Some(loop_key)),
        None => loop_key != "torque" || project_has_torque_sensor(code),
    }
}

fn module_has_enabled_child(code: &Value, module_id: &str, child_type: &str) -> bool {
    module_params(code, module_id)["children"]
        .as_array()
        .is_some_and(|arr| {
            arr.iter().any(|c| {
                c["type"].as_str() == Some(child_type) && c["enabled"].as_bool() != Some(false)
            })
        })
}

fn project_has_calibration(code: &Value, cal_key: &str) -> bool {
    let cal_features = code["calibrationFeatures"].as_array();
    let procedures = module_params(code, "algo-calibration")["procedures"].as_array();
    let zeroing = module_params(code, "app-sdo")["zeroing"].as_array();
    let in_arr = |opt: Option<&Vec<Value>>, target: &str| {
        opt.is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(target)))
    };
    match cal_key {
        "nonlinear" => {
            if cal_features.is_none() && procedures.is_none() {
                return project_has_motor_encoder(code);
            }
            in_arr(cal_features, "nonlinear")
                || in_arr(procedures, "motor_encoder_nonlinear")
                || in_arr(procedures, "output_encoder_nonlinear")
        }
        "electrical_zero" => {
            if cal_features.is_none() && procedures.is_none() {
                return project_has_motor_encoder(code);
            }
            in_arr(cal_features, "electrical_zero") || in_arr(procedures, "electrical_zero")
        }
        "friction" => {
            if cal_features.is_none() && procedures.is_none() {
                return true;
            }
            in_arr(cal_features, "friction") || in_arr(procedures, "friction")
        }
        "cogging" => {
            in_arr(procedures, "cogging")
                || (project_has_calibration(code, "friction")
                    && module_has_enabled_child(code, "algo-compensator", "friction"))
        }
        "harmonic_reducer_torque_ripple" => {
            if cal_features.is_none() && procedures.is_none() {
                return project_has_torque_sensor(code);
            }
            in_arr(cal_features, "harmonic_reducer_torque_ripple")
                || in_arr(procedures, "harmonic_reducer_torque_ripple")
        }
        "torque_zero" => {
            if zeroing.is_none() {
                return project_has_torque_sensor(code);
            }
            in_arr(zeroing, "torque_zero")
        }
        "output_zero" => {
            if zeroing.is_none() {
                return project_has_output_encoder(code);
            }
            in_arr(zeroing, "output_zero")
        }
        _ => true,
    }
}

fn project_has_fault(code: &Value, kind: &str) -> bool {
    let Some(faults) = code["configuration"]["design"]["faults"]
        .as_array()
        .or_else(|| code["project"]["firmware"]["faults"].as_array())
    else {
        return true;
    };
    faults.iter().any(|f| {
        let k = f["detection"]["kind"]
            .as_str()
            .or_else(|| f["id"].as_str())
            .unwrap_or("");
        k == kind && f["enabled"].as_bool() != Some(false)
    })
}

fn check_single_config_predicate(code: &Value, token: &str) -> bool {
    if !has_loaded_project(code) {
        return !matches!(token, "mode:if" | "mode:vf");
    }
    if let Some(mode_key) = token.strip_prefix("mode:") {
        return project_has_mode(code, mode_key);
    }
    if let Some(loop_key) = token.strip_prefix("loop:") {
        return project_has_control_loop(code, loop_key);
    }
    if let Some(flt_key) = token.strip_prefix("filter:") {
        if code["configuration"]["instances"]["algo-filter"].is_null() {
            return true;
        }
        return module_has_enabled_child(code, "algo-filter", flt_key);
    }
    if let Some(comp_key) = token.strip_prefix("comp:") {
        if code["configuration"]["instances"]["algo-compensator"].is_null() {
            return true;
        }
        let key = if comp_key == "cogging" {
            "friction"
        } else {
            comp_key
        };
        return module_has_enabled_child(code, "algo-compensator", key);
    }
    if let Some(cal_key) = token.strip_prefix("cal:") {
        return project_has_calibration(code, cal_key);
    }
    match token {
        "mode_switch_vel_pos" => {
            (project_has_mode(code, "csv") || project_has_mode(code, "pv"))
                && (project_has_mode(code, "csp") || project_has_mode(code, "pp"))
                && project_has_control_loop(code, "velocity")
                && project_has_control_loop(code, "position")
        }
        "obs:hfi" => {
            let angle_src = module_params(code, "algo-current")["angleSource"]
                .as_str()
                .unwrap_or("encoder");
            let startup = module_params(code, "algo-observer")["sensorlessStartup"].as_str();
            angle_src != "encoder" && startup == Some("hfi")
        }
        "obs:sensorless" => {
            let angle_src = module_params(code, "algo-current")["angleSource"]
                .as_str()
                .unwrap_or("encoder");
            !angle_src.is_empty() && angle_src != "encoder"
        }
        "obs:flux" => {
            if code["configuration"]["instances"]["algo-observer"].is_null() {
                return false;
            }
            module_has_enabled_child(code, "algo-observer", "flux")
        }
        "obs:smo" => {
            if code["configuration"]["instances"]["algo-observer"].is_null() {
                return false;
            }
            module_has_enabled_child(code, "algo-observer", "smo")
        }
        "obs:torque_dob" => {
            if code["configuration"]["instances"]["algo-observer"].is_null() {
                return false;
            }
            module_has_enabled_child(code, "algo-observer", "torque_dob")
        }
        "sched:sound" => {
            if let Some(arr) = code["optionalScheduleTasks"].as_array() {
                return arr.iter().any(|v| v.as_str() == Some("sound"));
            }
            if let Some(tasks) = code["configuration"]["design"]["schedule"]["tasks"].as_array() {
                return tasks.iter().any(|t| {
                    t["id"].as_str() == Some("sound") && t["enabled"].as_bool() == Some(true)
                });
            }
            false
        }
        "fault:command" => project_has_fault(code, "command"),
        "fault:overvelocity_or_oscillation" => {
            project_has_fault(code, "overvelocity")
                || project_has_fault(code, "control_oscillation")
        }
        "build:bootloader" => {
            let boot = code["configuration"]["build"]["deployment"]["boot"]
                .as_str()
                .or_else(|| code["project"]["firmware"]["build"]["deployment"]["boot"].as_str());
            !matches!(boot, Some("none"))
        }
        _ => true,
    }
}

impl TestCaseSpec {
    pub fn in_suite(&self, suite_kind: TestSuiteKind) -> bool {
        self.suites.contains(&suite_kind)
    }

    pub fn supports_hardware(&self, code: &Value) -> bool {
        for req in &self.requires_hardware {
            let ok = match req.as_str() {
                "motor_ntc" => project_has_motor_ntc(code),
                "motor_encoder" => project_has_motor_encoder(code),
                "output_encoder" => project_has_output_encoder(code),
                "dual_encoder" => {
                    project_has_motor_encoder(code) && project_has_output_encoder(code)
                }
                "torque_sensor" => project_has_torque_sensor(code),
                _ => true,
            };
            if !ok {
                return false;
            }
        }
        true
    }

    pub fn config_gap(&self, code: &Value) -> Option<ConfigGap> {
        if self.requires_config.is_empty() {
            return None;
        }
        let all_ok = self
            .requires_config
            .iter()
            .all(|token| check_single_config_predicate(code, token));
        if all_ok {
            None
        } else {
            Some(ConfigGap {
                reason: self
                    .config_hint
                    .clone()
                    .unwrap_or_else(|| "当前工程配置未启用该功能".into()),
                page_id: self
                    .config_page
                    .clone()
                    .unwrap_or_else(|| self.group.clone()),
            })
        }
    }

    pub fn is_visible_in(&self, suite_kind: TestSuiteKind, code: &Value) -> bool {
        if !self.in_suite(suite_kind) || !self.supports_hardware(code) {
            return false;
        }
        match suite_kind {
            TestSuiteKind::Release => true,
            TestSuiteKind::Factory => self.config_gap(code).is_none(),
            TestSuiteKind::Characteristic => false,
        }
    }

    #[cfg(test)]
    pub fn is_executable(&self, code: &Value) -> bool {
        self.supports_hardware(code) && self.config_gap(code).is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSuiteSpec {
    #[serde(default)]
    pub schema: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub defaults: SuiteDefaults,
    #[serde(default)]
    pub characteristic_defaults: CharacteristicDefaults,
    #[serde(default)]
    pub characteristic_cases: Vec<CharacteristicCaseSpec>,
    pub groups: Vec<TestGroupSpec>,
    pub cases: Vec<TestCaseSpec>,
}

fn external_catalog_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(dir) = std::env::var("RTCODE_CATALOG_DIR")
        && !dir.trim().is_empty()
    {
        paths.push(PathBuf::from(dir).join("hardware_tests.json"));
    }
    if let Ok(root) = std::env::var("RTCODE_ROOT")
        && !root.trim().is_empty()
    {
        paths.push(
            PathBuf::from(&root)
                .join("master/shared/catalog")
                .join("hardware_tests.json"),
        );
        paths.push(
            PathBuf::from(root)
                .join("catalog")
                .join("hardware_tests.json"),
        );
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        paths.push(
            dir.join("master/shared/catalog")
                .join("hardware_tests.json"),
        );
        paths.push(dir.join("catalog").join("hardware_tests.json"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        paths.push(
            cwd.join("master/shared/catalog")
                .join("hardware_tests.json"),
        );
        paths.push(cwd.join("catalog").join("hardware_tests.json"));
    }
    paths
}

pub fn load_suite() -> TestSuiteSpec {
    for candidate in external_catalog_candidates() {
        if let Ok(raw) = std::fs::read_to_string(&candidate)
            && let Ok(spec) = serde_json::from_str::<TestSuiteSpec>(&raw)
            && spec.schema_version >= 2
            && !spec.cases.is_empty()
            && !spec.characteristic_cases.is_empty()
        {
            return spec;
        }
    }
    serde_json::from_str(DEFAULT_CATALOG_JSON)
        .expect("embedded catalog/hardware_tests.json must be valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeSet;

    #[test]
    fn embedded_hardware_test_catalog_aligns_with_14_configure_groups_and_3_blocks() {
        let spec: TestSuiteSpec = serde_json::from_str(DEFAULT_CATALOG_JSON).unwrap();
        assert_eq!(spec.schema, "abd-foc-test-suite/v2");
        assert_eq!(spec.schema_version, 2);
        assert_eq!(spec.characteristic_cases.len(), 22);
        assert_eq!(
            spec.characteristic_cases
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec![
                "char_speed_ripple",
                "char_peak_speed",
                "char_no_load_startup_current",
                "char_startup_inrush_current",
                "char_no_load_torque_noise",
                "char_sensor_temp_drift",
                "char_no_load_breakaway_torque",
                "char_rated_thermal",
                "char_torque_ripple",
                "char_torque_response",
                "char_tn",
                "char_kt",
                "char_peak_torque",
                "char_overload",
                "char_min_detectable_torque",
                "char_rated_torque_noise",
                "char_eccentric_impact",
                "char_backdrive_start_torque",
                "char_reversal_peak_torque",
                "char_torque_loop_accuracy",
                "char_torque_loop_bandwidth",
                "char_collision_latency",
            ]
        );
        let group_ids: Vec<&str> = spec.groups.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(
            group_ids,
            vec![
                "board",
                "actuator",
                "algo-current",
                "algo-control",
                "algo-modulation",
                "algo-observer",
                "algo-compensator",
                "algo-filter",
                "algo-calibration",
                "app-scheduler",
                "app-state",
                "app-communication",
                "app-fault",
                "build",
            ]
        );

        let valid_groups: BTreeSet<&str> = group_ids.into_iter().collect();
        let mut seen = BTreeSet::new();
        for case in &spec.cases {
            assert!(seen.insert(case.id.as_str()), "duplicate id {}", case.id);
            assert!(valid_groups.contains(case.group.as_str()));
            assert!(!case.suites.is_empty());
            assert!(!case.title.trim().is_empty());
            assert!(!case.instructions.is_empty());
        }

        let neo = json!({
            "projectName": "NEO_75H_LD",
            "driverDevices": {"hasEncoder": true, "hasTorque": true},
            "calibrationFeatures": ["nonlinear", "electrical_zero", "friction", "harmonic_reducer_torque_ripple"],
            "configuration": {
                "catalog": {"actuators": [{"motor": {"ntcModel": "PT5_25E2", "ratedCurrentA": 10.889, "maxCurrentA": 33.234, "ratedVelocityRpm": 2500.0, "maxVelocityRpm": 5500.0}, "reducer": {"ratio": 51.0, "ratedOutputTorqueNm": 25.0, "maxOutputTorqueNm": 50.0}}]},
                "instances": {
                    "hw-drivers": {"parameters": {"encoderCapability": "present", "outputEncoderCapability": "present", "torqueCapability": "present"}},
                    "algo-current": {"parameters": {"angleSource": "encoder"}},
                    "algo-control": {"parameters": {"controlLoops": ["torque", "velocity", "position", "pd"]}},
                    "algo-observer": {"parameters": {"children": [{"type": "torque_dob", "enabled": true}, {"type": "flux", "enabled": true}]}},
                    "algo-filter": {"parameters": {"children": [{"type": "temperature_low_pass", "enabled": true}, {"type": "load_torque_low_pass", "enabled": true}]}},
                    "algo-compensator": {"parameters": {"children": [{"type": "friction", "enabled": true}]}},
                    "app-state": {"parameters": {"cia402Modes": ["pp", "pv", "pt", "csp", "csv", "cst", "pd", "asc", "hm"]}},
                    "app-sdo": {"parameters": {"zeroing": ["output_zero", "torque_zero"]}}
                }
            }
        });

        let yita = json!({
            "projectName": "YITA_100P_C",
            "driverDevices": {"hasEncoder": true, "hasTorque": false},
            "calibrationFeatures": ["nonlinear", "electrical_zero", "friction"],
            "configuration": {
                "catalog": {"actuators": [{"motor": {"ntcModel": "B3900_100K"}, "reducer": {"ratio": 100.0}}]},
                "instances": {
                    "hw-drivers": {"parameters": {"encoderCapability": "present", "outputEncoderCapability": "present", "torqueCapability": "absent"}},
                    "algo-current": {"parameters": {"angleSource": "encoder"}},
                    "algo-control": {"parameters": {"controlLoops": ["velocity", "position", "pd"]}},
                    "algo-observer": {"parameters": {"children": []}},
                    "algo-filter": {"parameters": {"children": [{"type": "temperature_low_pass", "enabled": true}]}},
                    "algo-compensator": {"parameters": {"children": [{"type": "friction", "enabled": true}]}},
                    "app-state": {"parameters": {"cia402Modes": ["pp", "pv", "pt", "csp", "csv", "cst", "pd", "asc"]}},
                    "app-sdo": {"parameters": {"zeroing": ["output_zero"]}}
                }
            }
        });

        let sensorless = json!({
            "projectName": "NEO_80E_GaN_FLYROUN_5010",
            "driverDevices": {"hasEncoder": false, "hasTorque": false},
            "calibrationFeatures": ["friction"],
            "configuration": {
                "catalog": {"actuators": [{"motor": {"ntcModel": ""}, "reducer": {"ratio": 1.0}}]},
                "instances": {
                    "hw-drivers": {"parameters": {"encoderCapability": "absent", "outputEncoderCapability": "absent", "torqueCapability": "absent"}},
                    "algo-current": {"parameters": {"angleSource": "flux"}},
                    "algo-control": {"parameters": {"controlLoops": ["velocity"]}},
                    "algo-observer": {"parameters": {"sensorlessStartup": "hfi", "children": [{"type": "flux", "enabled": true}, {"type": "smo", "enabled": true}]}},
                    "algo-filter": {"parameters": {"children": [{"type": "temperature_low_pass", "enabled": true}]}},
                    "algo-compensator": {"parameters": {"children": [{"type": "friction", "enabled": true}]}},
                    "app-state": {"parameters": {"cia402Modes": ["pv", "pt", "csv", "cst", "asc"]}},
                    "app-sdo": {"parameters": {"zeroing": []}}
                }
            }
        });

        let nom = project_actuator_nominal(&neo);
        assert!((nom.rated_output_torque_nm - 25.0).abs() < 1e-6);
        assert!((nom.max_output_torque_nm - 50.0).abs() < 1e-6);
        assert!((nom.reducer_ratio - 51.0).abs() < 1e-6);

        for case in &spec.cases {
            if case.requires_hardware.iter().any(|h| h == "torque_sensor") {
                assert!(case.is_visible_in(TestSuiteKind::Release, &neo));
                assert!(!case.is_visible_in(TestSuiteKind::Release, &yita));
                assert!(!case.is_visible_in(TestSuiteKind::Factory, &yita));
            }
            if case.requires_hardware.iter().any(|h| h == "motor_encoder") {
                assert!(!case.is_visible_in(TestSuiteKind::Release, &sensorless));
                assert!(!case.is_visible_in(TestSuiteKind::Factory, &sensorless));
            }
        }
        let act_ntc = spec.cases.iter().find(|c| c.id == "act_motor_ntc").unwrap();
        assert!(!act_ntc.is_visible_in(TestSuiteKind::Release, &sensorless));

        let vf_case = spec
            .cases
            .iter()
            .find(|c| c.id == "mod_vf_open_loop")
            .unwrap();
        assert!(vf_case.is_visible_in(TestSuiteKind::Release, &neo));
        assert!(vf_case.config_gap(&neo).is_some());
        assert!(!vf_case.is_executable(&neo));
        assert!(!vf_case.is_visible_in(TestSuiteKind::Factory, &neo));

        let hm_case = spec.cases.iter().find(|c| c.id == "state_mode_hm").unwrap();
        assert!(hm_case.config_gap(&neo).is_none());
        assert!(hm_case.is_executable(&neo));
        assert!(hm_case.is_visible_in(TestSuiteKind::Release, &yita));
        assert_eq!(hm_case.config_gap(&yita).unwrap().page_id, "app-state");
    }
}
