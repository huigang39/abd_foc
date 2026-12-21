use super::*;
use chrono::Timelike;
use nsh_core::prelude::Appearance;

pub const DAYLIGHT_START_HOUR: u32 = 7;
pub const DAYLIGHT_END_HOUR: u32 = 19;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppearanceMode {
    #[default]
    System,
    Schedule,
    Light,
    Dark,
}

impl AppearanceMode {
    pub fn from_action_str(raw: &str) -> Self {
        match raw {
            "light" => Self::Light,
            "dark" => Self::Dark,
            "schedule" | "time" => Self::Schedule,
            _ => Self::System,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Schedule => "schedule",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn resolve_for_hour(self, local_hour: u32) -> Appearance {
        match self {
            Self::System => Appearance::System,
            Self::Schedule => {
                if (DAYLIGHT_START_HOUR..DAYLIGHT_END_HOUR).contains(&local_hour) {
                    Appearance::Light
                } else {
                    Appearance::Dark
                }
            }
            Self::Light => Appearance::Light,
            Self::Dark => Appearance::Dark,
        }
    }

    pub fn resolve_now(self) -> Appearance {
        match self {
            Self::Schedule => self.resolve_for_hour(chrono::Local::now().hour()),
            other => other.resolve_for_hour(DAYLIGHT_START_HOUR),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioPreferences {
    #[serde(default)]
    pub developer_mode: bool,
    #[serde(default)]
    pub appearance: AppearanceMode,
}

impl StudioPreferences {
    pub fn load() -> Self {
        Self::load_from(&ToolPathsConfig::preferences_file())
    }

    pub fn save(&self) {
        self.save_to(&ToolPathsConfig::preferences_file());
    }

    pub fn load_from(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(self) {
            let _ = fs::write(path, bytes);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPathsConfig {
    pub rtcode: Option<String>,
    pub rtlink: Option<String>,
    pub rtscope: Option<String>,
}

impl ToolPathsConfig {
    pub fn config_dir() -> PathBuf {
        let base = if cfg!(target_os = "macos") {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|h| h.join("Library").join("Application Support"))
        } else if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA")
                .or_else(|| std::env::var_os("APPDATA"))
                .map(PathBuf::from)
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME")
                        .map(PathBuf::from)
                        .map(|h| h.join(".config"))
                })
        };

        let dir = base.unwrap_or_else(std::env::temp_dir).join("rtstudio");
        let _ = fs::create_dir_all(dir.as_path());
        dir
    }

    pub fn config_file() -> PathBuf {
        Self::config_dir().join("tools.json")
    }

    pub fn last_project_file() -> PathBuf {
        Self::config_dir().join("last_project.json")
    }

    pub fn preferences_file() -> PathBuf {
        Self::config_dir().join("preferences.json")
    }

    pub fn load() -> Self {
        fs::read(Self::config_file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        fs::write(Self::config_file(), bytes).map_err(|e| e.to_string())
    }

    pub fn dock_layouts_file() -> PathBuf {
        Self::config_dir().join("dock_layouts.json")
    }

    pub fn load_dock_layouts() -> Value {
        fs::read(Self::dock_layouts_file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_else(|| json!({}))
    }

    pub fn save_dock_layouts(doc: &Value) {
        if let Ok(bytes) = serde_json::to_vec_pretty(doc) {
            let _ = fs::write(Self::dock_layouts_file(), bytes);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoveredTools {
    pub rtcode_bin: Option<PathBuf>,
    pub rtlink_bin: Option<PathBuf>,
    pub rtscope_bin: Option<PathBuf>,
    pub rtcode_port: Option<u16>,
    pub rtlink_port: Option<u16>,
    pub rtscope_port: Option<u16>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheduled_appearance_uses_daylight_window_07_to_19() {
        for hour in [0, 6, 19, 20, 23] {
            assert_eq!(
                AppearanceMode::Schedule.resolve_for_hour(hour),
                Appearance::Dark,
                "hour {hour}"
            );
        }
        for hour in [7, 8, 12, 18] {
            assert_eq!(
                AppearanceMode::Schedule.resolve_for_hour(hour),
                Appearance::Light,
                "hour {hour}"
            );
        }
        assert_eq!(
            AppearanceMode::from_action_str("schedule"),
            AppearanceMode::Schedule
        );
        assert_eq!(
            AppearanceMode::from_action_str("time"),
            AppearanceMode::Schedule
        );
        assert_eq!(
            AppearanceMode::from_action_str("light"),
            AppearanceMode::Light
        );
        assert_eq!(
            AppearanceMode::from_action_str("dark"),
            AppearanceMode::Dark
        );
        assert_eq!(
            AppearanceMode::from_action_str("system"),
            AppearanceMode::System
        );
    }

    #[test]
    fn studio_preferences_default_to_user_mode_and_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("preferences.json");
        assert_eq!(
            StudioPreferences::load_from(&file),
            StudioPreferences {
                developer_mode: false,
                appearance: AppearanceMode::System,
            }
        );
        let saved = StudioPreferences {
            developer_mode: true,
            appearance: AppearanceMode::Schedule,
        };
        saved.save_to(&file);
        assert_eq!(StudioPreferences::load_from(&file), saved);
    }
}
