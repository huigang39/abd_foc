use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const DEFAULT_CATALOG_JSON: &str =
    include_str!("../../../../shared/catalog/hardware_tests.json");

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
    #[serde(default = "default_min_temp_c")]
    pub min_temp_c: f64,
    #[serde(default = "default_max_temp_c")]
    pub max_temp_c: f64,
    #[serde(default = "default_max_zero_velocity_rms")]
    pub max_zero_velocity_rms: f64,
    #[serde(default = "default_max_zero_current_rms")]
    pub max_zero_current_rms: f64,
    #[serde(default = "default_low_velocity_rad_s")]
    pub low_velocity_rad_s: f64,
    #[serde(default = "default_max_low_velocity_current_a")]
    pub max_low_velocity_current_a: f64,
    #[serde(default = "default_max_encoder_jitter_rad")]
    pub max_encoder_jitter_rad: f64,
    #[serde(default = "default_max_torque_jitter_nm")]
    pub max_torque_jitter_nm: f64,
    #[serde(default = "default_max_torque_static_abs_nm")]
    pub max_torque_static_abs_nm: f64,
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
fn default_min_temp_c() -> f64 {
    5.0
}
fn default_max_temp_c() -> f64 {
    75.0
}
fn default_max_zero_velocity_rms() -> f64 {
    0.15
}
fn default_max_zero_current_rms() -> f64 {
    2.0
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
fn default_max_torque_jitter_nm() -> f64 {
    0.5
}
fn default_max_torque_static_abs_nm() -> f64 {
    15.0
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
            min_temp_c: default_min_temp_c(),
            max_temp_c: default_max_temp_c(),
            max_zero_velocity_rms: default_max_zero_velocity_rms(),
            max_zero_current_rms: default_max_zero_current_rms(),
            low_velocity_rad_s: default_low_velocity_rad_s(),
            max_low_velocity_current_a: default_max_low_velocity_current_a(),
            max_encoder_jitter_rad: default_max_encoder_jitter_rad(),
            max_torque_jitter_nm: default_max_torque_jitter_nm(),
            max_torque_static_abs_nm: default_max_torque_static_abs_nm(),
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestCaseSpec {
    pub id: String,
    pub group: String,
    pub title: String,
    pub mode: TestMode,
    #[serde(default)]
    pub assist: Option<String>,
    #[serde(default = "default_true")]
    pub requires_connected: bool,
    #[serde(default)]
    pub requires_feature: Option<String>,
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

fn project_has_mode(code: &Value, mode_key: &str) -> bool {
    let list = code["project"]["firmware"]["modules"]["app-state"]["parameters"]["cia402Modes"]
        .as_array()
        .or_else(|| {
            code["configuration"]["instances"]["app-state"]["parameters"]["cia402Modes"].as_array()
        });
    match list {
        Some(arr) => arr.iter().any(|v| v.as_str() == Some(mode_key)),
        None => !matches!(mode_key, "if" | "vf"),
    }
}

impl TestCaseSpec {
    pub fn matches_project(&self, code: &Value) -> bool {
        let Some(feature) = self.requires_feature.as_deref() else {
            return true;
        };
        if !code.is_object() || code["projectName"].is_null() {
            return !matches!(feature, "mode:if" | "mode:vf");
        }
        if let Some(mode_key) = feature.strip_prefix("mode:") {
            return project_has_mode(code, mode_key);
        }
        match feature {
            "torque_sensor" => {
                code["driverDevices"]["hasTorque"] == true
                    || code["actuatorSensors"]
                        .as_array()
                        .is_some_and(|arr| arr.iter().any(|v| v == "torque"))
            }
            _ => true,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSuiteSpec {
    #[serde(default)]
    pub schema: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub defaults: SuiteDefaults,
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
            && !spec.cases.is_empty()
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
    fn embedded_hardware_test_catalog_is_consistent() {
        let spec: TestSuiteSpec = serde_json::from_str(DEFAULT_CATALOG_JSON).unwrap();
        assert_eq!(spec.schema, "abd-foc-test-suite/v1");
        assert_eq!(spec.groups.len(), 8);
        assert_eq!(spec.cases.len(), 31);

        let group_ids: BTreeSet<&str> = spec.groups.iter().map(|g| g.id.as_str()).collect();
        let mut seen_cases = BTreeSet::new();
        let mut auto_count = 0usize;
        let mut manual_count = 0usize;

        for case in &spec.cases {
            assert!(
                seen_cases.insert(case.id.as_str()),
                "duplicate test case id: {}",
                case.id
            );
            assert!(
                group_ids.contains(case.group.as_str()),
                "case {} references unknown group {}",
                case.id,
                case.group
            );
            assert!(!case.title.trim().is_empty());
            assert!(!case.instructions.is_empty());
            match case.mode {
                TestMode::Auto => auto_count += 1,
                TestMode::Manual => manual_count += 1,
            }
        }
        assert_eq!(auto_count, 15);
        assert_eq!(manual_count, 16);

        let neo = json!({
            "projectName": "NEO_75H_LD",
            "driverDevices": {"hasTorque": true},
            "project": {
                "firmware": {
                    "modules": {
                        "app-state": {
                            "parameters": {
                                "cia402Modes": ["pp", "pv", "pt", "csp", "csv", "cst", "pd", "asc", "hm"]
                            }
                        }
                    }
                }
            }
        });
        let yita = json!({
            "projectName": "YITA_100P",
            "driverDevices": {"hasTorque": false},
            "project": {
                "firmware": {
                    "modules": {
                        "app-state": {
                            "parameters": {
                                "cia402Modes": ["pp", "pv", "pt", "csp", "csv", "cst", "pd", "asc"]
                            }
                        }
                    }
                }
            }
        });
        assert_eq!(
            spec.cases
                .iter()
                .filter(|c| c.matches_project(&neo))
                .count(),
            29
        );
        assert_eq!(
            spec.cases
                .iter()
                .filter(|c| c.matches_project(&yita))
                .count(),
            25
        );

        let enc = spec
            .cases
            .iter()
            .find(|c| c.id == "sensor_static")
            .expect("sensor_static case exists");
        assert_eq!(enc.duration_s, Some(0.5));
        let mut defaults = spec.defaults.clone();
        assert_eq!(defaults.duration_for("sensor_static", 0.5), 0.5);
        defaults
            .case_durations_s
            .insert("sensor_static".into(), 15.0);
        assert_eq!(defaults.duration_for("sensor_static", 0.5), 15.0);
        defaults
            .case_durations_s
            .insert("sensor_static".into(), 9999.0);
        assert_eq!(defaults.duration_for("sensor_static", 0.5), 3600.0);
    }
}
