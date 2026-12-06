use crate::write_atomic;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EthercatPreferences {
    pub esi_files: Vec<PathBuf>,
    pub interface: String,
    pub cycle_us: u32,
    pub dc: bool,
}
impl Default for EthercatPreferences {
    fn default() -> Self {
        Self {
            esi_files: vec![],
            interface: String::new(),
            cycle_us: 1000,
            dc: false,
        }
    }
}
pub fn load_ethercat_preferences() -> EthercatPreferences {
    let load = || {
        let path = preferences_path()?.with_file_name("ethercat.json");
        if fs::metadata(&path).ok()?.len() > 1024 * 1024 {
            return None;
        }
        serde_json::from_slice::<EthercatPreferences>(&fs::read(path).ok()?).ok()
    };
    let mut preferences = load().unwrap_or_default();
    preferences.esi_files.truncate(32);
    preferences.cycle_us = preferences.cycle_us.clamp(100, 100_000);
    preferences
}
pub fn save_ethercat_preferences(preferences: &EthercatPreferences) -> Result<(), String> {
    let path = preferences_path()
        .ok_or("无法找到设置目录。")?
        .with_file_name("ethercat.json");
    let bytes = serde_json::to_vec_pretty(preferences).map_err(|e| e.to_string())?;
    write_atomic(&path, &bytes)
}

pub fn load_ethercat_update() -> Result<Option<serde_json::Value>, String> {
    let path = preferences_path()
        .ok_or("无法找到设置目录。")?
        .with_file_name("ethercat-update.json");
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("无法读取上次传输记录：{error}")),
    };
    if metadata.len() > 64 * 1024 {
        return Err("上次传输记录过大，无法读取。".into());
    }
    let bytes = fs::read(path).map_err(|error| format!("无法读取上次传输记录：{error}"))?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|error| format!("上次传输记录损坏：{error}"))
}

pub fn save_ethercat_update(receipt: &serde_json::Value) -> Result<(), String> {
    let path = preferences_path()
        .ok_or("无法找到设置目录。")?
        .with_file_name("ethercat-update.json");
    let bytes = serde_json::to_vec_pretty(receipt).map_err(|error| error.to_string())?;
    if bytes.len() > 64 * 1024 {
        return Err("传输记录过大，无法保存。".into());
    }
    write_atomic(&path, &bytes)
}

pub fn load_ui_locale() -> Option<String> {
    let bytes = fs::read(preferences_path()?).ok()?;
    serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()?
        .get("locale")?
        .as_str()
        .map(str::to_owned)
}

pub fn save_ui_locale(locale: &str) -> Result<(), String> {
    let path = preferences_path()
        .ok_or_else(|| rtcore::tr!("settings.preference_directory_unavailable").to_owned())?;
    let json = serde_json::to_vec_pretty(&serde_json::json!({"locale": locale}))
        .map_err(|error| error.to_string())?;
    write_atomic(&path, &json)
}

pub(crate) fn preferences_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    let root =
        std::path::PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support");
    #[cfg(target_os = "windows")]
    let root = std::path::PathBuf::from(std::env::var_os("APPDATA")?);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config"))
        })?;
    Some(rtcore::paths::renamed_directory(&root, "abd_foc", "adb_foc").join("preferences.json"))
}

pub fn load_display_units() -> rtcore::units::DisplayUnits {
    let load = || {
        let path = preferences_path()?.with_file_name("display-units.json");
        if fs::metadata(&path).ok()?.len() > 4096 {
            return None;
        }
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    };
    load().unwrap_or_default()
}

pub fn save_display_units(units: rtcore::units::DisplayUnits) -> Result<(), String> {
    let path = preferences_path()
        .ok_or("无法找到设置目录。")?
        .with_file_name("display-units.json");
    write_atomic(
        &path,
        &serde_json::to_vec_pretty(&units).map_err(|error| error.to_string())?,
    )
}

pub fn load_position_single_turn() -> bool {
    let load = || {
        let path = preferences_path()?.with_file_name("position-single-turn.json");
        if fs::metadata(&path).ok()?.len() > 32 { return None; }
        serde_json::from_slice::<bool>(&fs::read(path).ok()?).ok()
    };
    load().unwrap_or(false)
}

pub fn save_position_single_turn(enabled: bool) -> Result<(), String> {
    let path = preferences_path().ok_or("无法找到设置目录。")?
        .with_file_name("position-single-turn.json");
    write_atomic(&path, if enabled { b"true" } else { b"false" })
}

fn command_waveforms(bytes: Option<&[u8]>) -> [rtcore::waveform::Config; 3] {
    let defaults = [
        rtcore::waveform::Config::for_mode(rtcore::ControlMode::Speed),
        rtcore::waveform::Config::for_mode(rtcore::ControlMode::Current),
        rtcore::waveform::Config::for_mode(rtcore::ControlMode::Pd),
    ];
    let saved = bytes
        .and_then(|bytes| serde_json::from_slice::<Vec<rtcore::waveform::Config>>(bytes).ok())
        .filter(|values| (2..=3).contains(&values.len()))
        .unwrap_or_default();
    let mut values = defaults;
    for (value, saved) in values.iter_mut().zip(saved) {
        if saved.validate().is_ok() {
            *value = saved;
        }
    }
    values
}

pub fn load_command_waveforms() -> [rtcore::waveform::Config; 3] {
    let load = || {
        let path = preferences_path()?.with_file_name("command-waveforms.json");
        if fs::metadata(&path).ok()?.len() > 16 * 1024 {
            return None;
        }
        fs::read(path).ok()
    };
    command_waveforms(load().as_deref())
}

pub fn save_command_waveforms(values: &[rtcore::waveform::Config; 3]) -> Result<(), String> {
    for value in values {
        value.validate()?;
    }
    let path = preferences_path()
        .ok_or("无法找到设置目录。")?
        .with_file_name("command-waveforms.json");
    write_atomic(
        &path,
        &serde_json::to_vec_pretty(values).map_err(|error| error.to_string())?,
    )
}



pub fn load_fft_points() -> usize {
    let load = || {
        let path = preferences_path()?.with_file_name("scope.json");
        if fs::metadata(&path).ok()?.len() > 4096 {
            return None;
        }
        let value: serde_json::Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        usize::try_from(value["fftPoints"].as_u64()?).ok()
    };
    load()
        .filter(|points| rtscope::FFT_POINTS.contains(points))
        .unwrap_or(rtscope::DEFAULT_FFT_POINTS)
}

pub fn load_scope_styles() -> rtscope::Styles {
    let load = || {
        let path = preferences_path()?.with_file_name("scope-styles.json");
        if fs::metadata(&path).ok()?.len() > 256 * 1024 {
            return None;
        }
        serde_json::from_slice::<rtscope::Styles>(&fs::read(path).ok()?).ok()
    };
    let mut styles = load().unwrap_or_default();
    styles.sanitize();
    styles
}

pub fn load_scope_panel_names() -> std::collections::BTreeMap<String, String> {
    let load = || {
        let path = preferences_path()?.with_file_name("scope-panel-names.json");
        if fs::metadata(&path).ok()?.len() > 256 * 1024 {
            return None;
        }
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    };
    load().unwrap_or_default()
}

pub fn save_scope_panel_names(
    names: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    let path = preferences_path()
        .ok_or("无法找到设置目录。")?
        .with_file_name("scope-panel-names.json");
    write_atomic(
        &path,
        &serde_json::to_vec_pretty(names).map_err(|error| error.to_string())?,
    )
}

pub fn save_scope_style(
    signal: &rtscope::Signal,
    style: rtscope::CurveStyle,
) -> Result<(), String> {
    let mut styles = load_scope_styles();
    styles.set(signal, style);
    let path = preferences_path()
        .ok_or("无法找到设置目录。")?
        .with_file_name("scope-styles.json");
    write_atomic(
        &path,
        &serde_json::to_vec_pretty(&styles).map_err(|error| error.to_string())?,
    )
}

pub fn load_sample_rate_hz() -> u32 {
    let load = || {
        let path = preferences_path()?.with_file_name("sampling.json");
        if fs::metadata(&path).ok()?.len() > 4096 {
            return None;
        }
        let value: serde_json::Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        u32::try_from(value["targetHz"].as_u64()?).ok()
    };
    load()
        .filter(|hz| (1..=rtcore::MAX_SAMPLE_RATE_HZ).contains(hz))
        .unwrap_or(rtcore::DEFAULT_SAMPLE_RATE_HZ)
}

pub fn save_sample_rate_hz(hz: u32) -> Result<(), String> {
    if !(1..=rtcore::MAX_SAMPLE_RATE_HZ).contains(&hz) {
        return Err(format!(
            "采样频率应为 1～{} Hz。",
            rtcore::MAX_SAMPLE_RATE_HZ
        ));
    }
    let path = preferences_path()
        .ok_or("无法找到设置目录。")?
        .with_file_name("sampling.json");
    write_atomic(
        &path,
        &serde_json::to_vec(&serde_json::json!({"targetHz": hz, "highSpeed": load_high_speed_sampling()}))
            .map_err(|error| error.to_string())?,
    )
}

pub fn load_high_speed_sampling() -> bool {
    let load = || {
        let path = preferences_path()?.with_file_name("sampling.json");
        if fs::metadata(&path).ok()?.len() > 4096 { return None; }
        let value: serde_json::Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        value["highSpeed"].as_bool()
    };
    load().unwrap_or_else(|| load_sample_rate_hz() > 1000)
}

pub fn save_high_speed_sampling(enabled: bool) -> Result<(), String> {
    let path = preferences_path().ok_or("无法找到设置目录。")?.with_file_name("sampling.json");
    write_atomic(&path, &serde_json::to_vec(&serde_json::json!({"targetHz": load_sample_rate_hz(), "highSpeed": enabled})).map_err(|error| error.to_string())?)
}

pub fn save_fft_points(points: usize) -> Result<(), String> {
    if !rtscope::FFT_POINTS.contains(&points) {
        return Err("FFT 点数无效。".into());
    }
    let path = preferences_path()
        .ok_or("无法找到设置目录。")?
        .with_file_name("scope.json");
    write_atomic(
        &path,
        &serde_json::to_vec(&serde_json::json!({"fftPoints": points}))
            .map_err(|e| e.to_string())?,
    )
}

pub fn load_workspace_layout() -> Option<serde_json::Value> {
    let path = preferences_path()?.with_file_name("workspace-layout.json");
    if fs::metadata(&path).ok()?.len() > 1024 * 1024 {
        return None;
    }
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

pub fn save_workspace_layout(layout: &serde_json::Value) -> Result<(), String> {
    let path = preferences_path()
        .ok_or("无法找到设置目录。")?
        .with_file_name("workspace-layout.json");
    let bytes = serde_json::to_vec(layout).map_err(|e| e.to_string())?;
    if bytes.len() > 1024 * 1024 {
        return Err("窗口布局过大，请恢复默认布局。".into());
    }
    write_atomic(&path, &bytes)
}
