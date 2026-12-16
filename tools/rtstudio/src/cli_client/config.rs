use super::*;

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
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn config_file() -> PathBuf {
        Self::config_dir().join("tools.json")
    }

    pub fn last_project_file() -> PathBuf {
        Self::config_dir().join("last_project.json")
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
