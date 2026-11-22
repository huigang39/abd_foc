use rtcore::Project;
pub mod recording;
pub use recording::*;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
static SAVE_SEQUENCE: AtomicU64 = AtomicU64::new(0);
pub fn load_project(path: &Path) -> Result<Project, String> {
    let metadata = fs::metadata(path).map_err(|e| e.to_string())?;
    if metadata.len() > 4 * 1024 * 1024 {
        return Err(rtcore::tr!("rtstore.project_too_large").into());
    }
    let value: serde_json::Value =
        serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| rtcore::tr!("rtstore.invalid_project_format", error = e))?;
    if value.get("schemaVersion").is_some() {
        return rtcore::configuration::Configuration::parse(value).map(Project::from_configuration);
    }
    let mut p: Project = serde_json::from_value(value)
        .map_err(|e| rtcore::tr!("rtstore.invalid_project_format", error = e))?;
    if p.schema_version != 1 {
        return Err(rtcore::tr!(
            "rtstore.unsupported_project_version",
            version = p.schema_version
        ));
    }
    if let Some(config) = &mut p.configuration {
        *config = rtcore::configuration::Configuration::parse(config.0.clone())?;
    }
    Ok(p)
}
pub fn save_project(path: &Path, project: &Project) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(project).map_err(|e| e.to_string())?;
    serde_json::from_slice::<Project>(&bytes)
        .map_err(|_| rtcore::tr!("rtstore.unsavable_number").to_owned())?;
    write_atomic(path, &bytes)
}
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let sequence = SAVE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        ".foc-save-{}-{nonce}-{sequence}.tmp",
        std::process::id()
    ));
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)
        .map_err(|error| error.to_string())?;
    let result = (|| {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temp, path)
    })()
    .map_err(|e: std::io::Error| e.to_string());
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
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

fn preferences_path() -> Option<std::path::PathBuf> {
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
    Some(root.join("adb_foc/preferences.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_roundtrip_keeps_configuration() {
        let path = std::env::temp_dir().join(format!("foc-test-{}.json", std::process::id()));
        let mut p = Project::example();
        p.peripherals.current_count = 2;
        p.peripherals.current_adc[0].sample_cycles = 8.5;
        p.peripherals.uart_parity = "even".into();
        p.peripherals.temperatures.push(rtcore::TemperatureInput {
            location: "motor_uv".into(),
            sensor: "custom".into(),
            pin: "PC2".into(),
            adc: rtcore::AdcInput {
                instance: "ADC2".into(),
                channel: "INP12".into(),
                sample_cycles: 16.5,
            },
        });
        save_project(&path, &p).unwrap();
        assert_eq!(load_project(&path).unwrap(), p);
        let _ = fs::remove_file(path);
    }
    #[test]
    fn original_configuration_roundtrip_preserves_extra_parameters() {
        let path = std::env::temp_dir().join(format!("foc-reference-{}.json", std::process::id()));
        let mut project = Project::reference_example();
        let config = project.configuration.as_mut().unwrap();
        config.set_parameter("alg-filter","children",serde_json::json!([{
            "id":"load_torque_low_pass","type":"load_torque_low_pass","name":"Filter","compiled":true,"enabled":true,"routing":{"source":"sensor.torque"},"parameters":{"cutoffHz":75}
        }]));
        config.0["design"]["retainedContract"] =
            serde_json::json!({"signal":"sensor.output_angle","scale":0.125});
        save_project(&path, &project).unwrap();
        assert_eq!(load_project(&path).unwrap(), project);
        write_atomic(
            &path,
            &serde_json::to_vec(&project.configuration_document()).unwrap(),
        )
        .unwrap();
        let imported = load_project(&path).unwrap();
        assert_eq!(
            imported.configuration_document(),
            project.configuration_document()
        );
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn invalid_numeric_draft_does_not_replace_saved_project() {
        let path = std::env::temp_dir().join(format!("foc-invalid-{}.json", std::process::id()));
        let original = Project::example();
        save_project(&path, &original).unwrap();
        let mut invalid = original.clone();
        invalid.motor.resistance_ohm = f64::NAN;
        assert!(save_project(&path, &invalid).is_err());
        assert_eq!(load_project(&path).unwrap(), original);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn legacy_project_loads_default_peripherals() {
        let original = Project::example();
        let mut json = serde_json::to_value(&original).unwrap();
        json.as_object_mut().unwrap().remove("peripherals");
        let loaded: Project = serde_json::from_value(json).unwrap();
        assert_eq!(loaded, original);
    }

    #[test]
    fn parallel_saves_use_distinct_temporary_files() {
        let root = std::env::temp_dir().join(format!("foc-parallel-{}", std::process::id()));
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(12));
        let workers: Vec<_> = (0..12)
            .map(|index| {
                let path = root.join(format!("{index}.json"));
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let project = Project::example();
                    barrier.wait();
                    save_project(&path, &project).unwrap();
                    assert_eq!(load_project(&path).unwrap(), project);
                    fs::remove_file(path).unwrap();
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        fs::remove_dir(root).unwrap();
    }
}
