#[cfg(test)]
static PROJECT_DIR_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
pub fn example_document() -> serde_json::Value {
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("../../../project/NEO_75H_KW/NEO_75H_KW.json"))
            .expect("标准工程 example.json 有效");
    let renames = [
        ("bsp-peripherals", "hw-board"),
        ("bsp-drivers", "hw-drivers"),
        ("bsp-platform", "hw-platform"),
        ("bsp-safety", "hw-safety"),
        ("app-control", "app-motion"),
        ("app-communication", "app-comms"),
        ("app-fault", "app-safety"),
        ("app-scheduler", "app-runtime"),
        ("alg-compensator", "foc-compensation"),
        ("alg-current", "foc-current"),
        ("alg-modulation", "foc-modulation"),
        ("alg-observer", "foc-observer"),
        ("alg-filter", "foc-filter"),
        ("alg-feedback", "foc-feedback"),
        ("alg-lifecycle", "foc-lifecycle"),
    ];
    fn rename(value: &mut serde_json::Value, renames: &[(&str, &str)]) {
        match value {
            serde_json::Value::Object(map) => {
                for (old, new) in renames {
                    if let Some(entry) = map.remove(*old) {
                        map.insert((*new).to_string(), entry);
                    }
                }
                for (_, entry) in map.iter_mut() {
                    rename(entry, renames);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    rename(item, renames);
                }
            }
            _ => {}
        }
    }
    rename(&mut value, &renames);
    for driver in value["catalog"]["drivers"]
        .as_array_mut()
        .into_iter()
        .flatten()
    {
        if let Some(range) = driver["busVoltageRangeV"].as_str()
            && let Some((min, max)) = range.split_once('-').and_then(|(min, max)| {
                Some((
                    min.trim().parse::<f64>().ok()?,
                    max.trim().parse::<f64>().ok()?,
                ))
            })
        {
            driver["busVoltageMinV"] = min.into();
            driver["busVoltageMaxV"] = max.into();
        }
        if let Some(object) = driver.as_object_mut() {
            object.remove("busVoltageRangeV");
        }
    }
    value
}

#[allow(dead_code)]
pub mod assembly_reports;
#[allow(dead_code)]
pub mod build_review;
#[allow(dead_code)]
pub mod cli;
#[allow(dead_code)]
pub mod codeforge;
#[allow(dead_code)]
pub mod compiler;
#[allow(dead_code)]
pub mod compiler_foc;
#[allow(dead_code)]
pub mod driver_integration;
#[allow(dead_code)]
pub mod driver_registration;
#[allow(dead_code)]
pub mod generator;
#[allow(dead_code)]
pub mod model;
#[allow(dead_code)]
pub mod model_validation;
#[allow(dead_code)]
pub mod module_compiler;
#[allow(dead_code)]
pub mod process;
#[allow(dead_code)]
pub mod runtime_configuration;
#[allow(dead_code)]
pub mod toolchains;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const MODULE_ID_MAP: &[(&str, &str)] = &[
    ("bsp-peripherals", "hw-board"),
    ("bsp-drivers", "hw-drivers"),
    ("bsp-platform", "hw-platform"),
    ("bsp-safety", "hw-safety"),
    ("alg-current", "foc-current"),
    ("alg-modulation", "foc-modulation"),
    ("alg-feedback", "foc-feedback"),
    ("alg-observer", "foc-observer"),
    ("alg-filter", "foc-filter"),
    ("alg-compensator", "foc-compensation"),
    ("alg-lifecycle", "foc-lifecycle"),
    ("app-control", "app-motion"),
    ("app-communication", "app-comms"),
    ("app-scheduler", "app-runtime"),
    ("app-fault", "app-safety"),
];

pub fn workspace_root() -> PathBuf {
    std::env::var("ADB_FOC_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
        })
}

pub fn sync_toolchain(view: &mut Value, root: &Path) {
    ensure_toolchain_path(root);
    let list: Vec<Value> = crate::toolchains::discover(root);
    let Some(toolchain) = list.iter().find(|item| item["supported"] == true) else {
        return;
    };
    view["build"]["compiler"] = toolchain["compiler"].clone();
    view["build"]["version"] = toolchain["version"].clone();
    view["build"]["toolchainId"] = toolchain["id"].clone();
}

fn ensure_toolchain_path(root: &Path) {
    static DONE: std::sync::Once = std::sync::Once::new();
    DONE.call_once(|| {
        let bundled = root.join(".tools/arm-gcc/bin");
        if !bundled.is_dir() {
            return;
        }
        let mut parts: Vec<std::ffi::OsString> = vec![
            bundled.into_os_string(),
            std::ffi::OsString::from("/opt/homebrew/bin"),
        ];
        if let Ok(path) = std::env::var("PATH") {
            parts.extend(std::env::split_paths(&path).map(|p| p.into_os_string()));
        }
        if let Ok(joined) = std::env::join_paths(parts) {
            // SAFETY:单次初始化,GUI 进程内先于任何 GCC 子进程调用。
            unsafe {
                std::env::set_var("PATH", joined);
            }
        }
    });
}

fn run_codeforge(action: &str, project: &Value, output: &Path) -> Result<Value, String> {
    let root = workspace_root();
    let mut view = legacy_view(project);
    sync_toolchain(&mut view, &root);
    ensure_toolchain_path(&root);
    let staged = std::env::temp_dir().join(format!("adb-foc-project-{}.json", std::process::id()));
    std::fs::write(
        &staged,
        serde_json::to_vec(&view).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let _ = std::fs::create_dir_all(output);
    let args = vec![
        action.to_owned(),
        "--root".to_owned(),
        root.canonicalize()
            .unwrap_or_else(|_| root.clone())
            .display()
            .to_string(),
        "--project".to_owned(),
        staged.display().to_string(),
        "--output".to_owned(),
        output
            .canonicalize()
            .unwrap_or_else(|_| output.to_path_buf())
            .display()
            .to_string(),
    ];
    cli::run(&args)
}

pub fn project_document(project: &rtcore::Project) -> Value {
    let mut owned = project.clone();
    owned.ensure_configuration();
    owned.sync_configuration();
    owned.document().clone()
}

pub fn legacy_view(project: &Value) -> Value {
    let mut view = project.clone();
    if let Some(drivers) = view["catalog"]["drivers"].as_array_mut() {
        for driver in drivers {
            if let Some(hardware) = driver["hardware"].as_object_mut() {
                for (current, legacy) in [
                    ("bsp-peripherals", "hw-board"),
                    ("bsp-drivers", "hw-drivers"),
                    ("bsp-platform", "hw-platform"),
                    ("bsp-safety", "hw-safety"),
                ] {
                    if let Some(entry) = hardware.remove(current) {
                        hardware.insert(legacy.to_string(), entry);
                    }
                }
            }
        }
    }
    let rename_keys = |object: &mut serde_json::Map<String, Value>| {
        for &(current, legacy) in MODULE_ID_MAP {
            for key in object.keys().cloned().collect::<Vec<_>>() {
                if key == current {
                    let entry = object.remove(&key).expect("key present");
                    object.insert(legacy.to_string(), entry);
                } else if let Some(suffix) = key.strip_prefix(current) {
                    let renamed = format!("{legacy}{suffix}");
                    let entry = object.remove(&key).expect("key present");
                    object.insert(renamed, entry);
                }
            }
        }
    };
    if let Some(instances) = view["instances"].as_object_mut() {
        rename_keys(instances);
    }
    if let Some(assignments) = view["execution"]["assignments"].as_object_mut() {
        rename_keys(assignments);
    }
    if let Some(contracts) = view["design"]["moduleContracts"].as_object_mut() {
        rename_keys(contracts);
    }
    if let Some(structures) = view["design"]["structures"].as_object_mut() {
        rename_keys(structures);
    }
    if let Some(optimizations) = view["build"]["moduleOptimizations"].as_object_mut() {
        rename_keys(optimizations);
    }

    if let Some(drivers) = view["catalog"]["drivers"].as_array_mut() {
        for driver in drivers {
            if !driver["busVoltageRangeV"].is_null() {
                let text = driver["busVoltageRangeV"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                let (min, max) = text
                    .split_once('-')
                    .and_then(|(min, max)| {
                        Some((
                            min.trim().parse::<f64>().ok()?,
                            max.trim().parse::<f64>().ok()?,
                        ))
                    })
                    .unwrap_or((0.0, 0.0));
                driver["busVoltageMinV"] = json!(min);
                driver["busVoltageMaxV"] = json!(max);
                driver
                    .as_object_mut()
                    .expect("driver 是对象")
                    .remove("busVoltageRangeV");
            }
        }
    }
    view
}

pub struct BundleFile {
    pub name: &'static str,
    pub contents: String,
}

pub fn configuration_bundle(p: &rtcore::Project) -> Result<Vec<BundleFile>, String> {
    let issues = rtcore::validation::validate(p);
    if issues
        .iter()
        .any(|issue| issue.severity == rtcore::Severity::Error)
    {
        return Err("工程配置存在错误,请先在配置检查中解决后再导出。".into());
    }
    let configuration = serde_json::to_string_pretty(p.document()).unwrap_or_default();
    Ok(vec![
        BundleFile {
            name: "project.foc.json",
            contents: configuration,
        },
        BundleFile {
            name: "build-plan.json",
            contents: json!({"firmwareReady":false,"artifactKind":"configuration-only"})
                .to_string(),
        },
        BundleFile {
            name: "pin-map.csv",
            contents: String::new(),
        },
        BundleFile {
            name: "README.txt",
            contents: String::new(),
        },
    ])
}

pub fn inspect(project: &rtcore::Project) -> Result<Value, String> {
    run_codeforge("inspect", &project_document(project), &std::env::temp_dir())
}

pub fn generate(project: &rtcore::Project, output: &Path) -> Result<Value, String> {
    run_codeforge("generate", &project_document(project), output)
}

pub fn friendly_error(error: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(error) else {
        return error.to_owned();
    };
    let issues: Vec<String> = value["issues"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|issue| issue["level"] == "error")
                .filter_map(|issue| issue["message"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if issues.is_empty() {
        return error.to_owned();
    }
    let preview = issues
        .first()
        .map(|first| first.chars().take(80).collect::<String>())
        .unwrap_or_default();
    if issues.len() == 1 {
        format!("固件生成被配置校验拦截：{preview}")
    } else {
        format!(
            "固件生成被配置校验拦截，共 {} 项问题。第一项：{preview}（其余见配置检查）",
            issues.len()
        )
    }
}

pub fn build(project: &rtcore::Project, output: &Path) -> Result<Value, String> {
    run_codeforge("build", &project_document(project), output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_project_generates_and_compiles_foc_firmware() {
        let document: serde_json::Value =
            serde_json::from_str(include_str!("../../../project/NEO_75H_KW/NEO_75H_KW.json"))
                .expect("标准工程 example.json 有效");

        #[allow(unsafe_op_in_unsafe_fn)]
        unsafe {
            std::env::set_var("STM32CUBE_H7", "/Users/huigang39/Downloads/neofsa");
            std::env::set_var(
                "ABD_SSC_ROOT",
                "/Users/huigang39/Downloads/neofsa/CM4/EthComm/EtherCAT/SSC/Src",
            );
        }
        let configuration =
            rtcore::configuration::Configuration::parse(document).expect("neo-foc 配置解析");
        let project = rtcore::Project::from_configuration(configuration);
        let output =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../project/NEO_75H_KW");
        let _guard = PROJECT_DIR_LOCK.lock();
        for entry in ["firmware", "build", "vendor", "target", "include"] {
            let _ = std::fs::remove_dir_all(output.join(entry));
        }

        let result = build(&project, &output).expect("示例工程必须能生成并编译固件");
        let artifacts = result["artifacts"]
            .as_array()
            .expect("artifacts array")
            .iter()
            .map(|artifact| {
                (
                    artifact["kind"].as_str().unwrap_or_default().to_owned(),
                    artifact["path"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect::<Vec<_>>();
        for (kind, path) in &artifacts {
            eprintln!("ARTIFACT {kind} -> {path}");
        }
        assert!(
            artifacts.iter().any(|(_, path)| path.ends_with(".hex")),
            "应产出合并 HEX:{artifacts:?}"
        );
        for (_, path) in &artifacts {
            assert!(std::path::Path::new(path).is_file(), "产物文件存在:{path}");
        }
    }
}

#[cfg(test)]
mod combination_matrix {
    use super::*;
    use serde_json::json;

    fn base_document() -> serde_json::Value {
        rtcore::configuration::Configuration::example().0
    }

    fn set_method(doc: &mut serde_json::Value, method: &str) {
        doc["instances"]["alg-modulation"]["parameters"]["method"] = json!(method);
    }

    fn set_angle_source(doc: &mut serde_json::Value, source: &str) {
        doc["instances"]["alg-feedback"]["parameters"]["angleSource"] = json!(source);
        doc["instances"]["alg-feedback"]["runtimeEnabled"] = json!(true);
    }

    fn enable_speed(doc: &mut serde_json::Value) {
        for module in ["app-motion", "alg-feedback", "alg-observer"] {
            doc["instances"][module]["enabled"] = json!(true);
            doc["instances"][module]["runtimeEnabled"] = json!(true);
        }
        doc["instances"]["app-motion"]["parameters"]["controlLoops"] = json!(["speed"]);
        doc["instances"]["app-motion"]["parameters"]["outerHz"] = json!(200.0);
        doc["instances"]["app-control"]["parameters"]["controlLoops"] = json!(["speed"]);
        for (key, value) in [
            ("speedKp", json!(0.4)),
            ("speedKi", json!(0.05)),
            ("speedKd", json!(0.0)),
        ] {
            doc["instances"]["app-motion"]["parameters"][key] = value.clone();
            doc["instances"]["app-control"]["parameters"][key] = value;
        }
        doc["instances"]["alg-observer"]["parameters"]["children"] = json!([{
            "id": "motor_pll", "type": "motor_pll", "name": "电机速度锁相环",
            "compiled": true, "enabled": true,
            "parameters": {"bandwidthHz": 50.0}
        }]);
    }

    fn set_torque(doc: &mut serde_json::Value, capability: &str) {
        let drivers = &mut doc["instances"]["bsp-drivers"]["parameters"];
        drivers["torqueCapability"] = json!(capability);
        if capability != "present" {
            return;
        }
        drivers["torqueSensorModel"] = json!("KW");
        drivers["torqueSensorInterface"] = json!("rs485");
        drivers["torqueSensorResource"] = json!("USART3");
        drivers["torqueSensorBitrate"] = json!(256000);
        drivers["torqueSensorTimeoutUs"] = json!(5000);
        drivers["torqueSensorUnit"] = json!("nm");
        drivers["torqueSensorDirection"] = json!("positive");
        drivers["torqueSensorTiming"] = json!("periodic");
        drivers["torqueSensorRateHz"] = json!(1000);
        drivers["torqueSensorCommands"] = json!([]);
        let resources = &mut doc["instances"]["bsp-peripherals"]["parameters"]["resources"];
        if !resources
            .as_array()
            .is_some_and(|list| list.iter().any(|r| r["id"] == "USART3"))
        {
            resources.as_array_mut().expect("resources").push(json!({
                "id": "USART3", "kind": "uart", "instance": "USART3",
                "name": "力矩传感器接口",
                "pins": {"TX": "PD8", "RX": "PD9", "DE": "PD12"},
                "settings": {"bitrate": 256000, "physical": "rs485",
                    "parity": "none", "stopBits": "1"}
            }));
        }
    }

    fn set_predriver(doc: &mut serde_json::Value, model: &str) {
        doc["instances"]["bsp-drivers"]["parameters"]["gateDriverModel"] = json!(model);
    }

    fn set_temperature(doc: &mut serde_json::Value, channels: usize) {
        let resources = doc["instances"]["bsp-peripherals"]["parameters"]["resources"]
            .as_array_mut()
            .expect("resources");
        resources.retain(|r| r["preset"] != "temperature");
        let templates = [
            json!({"id": "temp-inverter", "kind": "adc", "preset": "temperature",
                "name": "逆变器温度", "instance": "ADC2", "pins": {"INP15": "PA3"},
                "settings": {"ntcModel": "NCP15XV103J03RC", "adcBits": 14,
                    "sampleCycles": 32.5, "trigger": ""}}),
            json!({"id": "temp-motor", "kind": "adc", "preset": "temperature",
                "name": "电机温度 UV 相", "instance": "ADC1", "pins": {"INP16": "PA0"},
                "settings": {"ntcModel": "PT5_25E2", "adcBits": 14,
                    "sampleCycles": 32.5, "trigger": ""}}),
        ];
        for template in templates.iter().take(channels) {
            resources.push(template.clone());
        }
        if channels >= 2 {
            doc["catalog"]["actuators"][0]["motor"]["ntcModel"] = json!("NCP15XV103J03RC");
        }
    }

    fn build_combination(tag: &str, doc: &serde_json::Value) {
        let configuration = rtcore::configuration::Configuration::parse(doc.clone())
            .unwrap_or_else(|error| panic!("{tag}: 配置解析失败 {error}"));
        let project = rtcore::Project::from_configuration(configuration);
        let output =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../project/NEO_75H_KW");
        let _guard = PROJECT_DIR_LOCK.lock();
        for entry in ["firmware", "build", "vendor", "target"] {
            let _ = std::fs::remove_dir_all(output.join(entry));
        }
        let result =
            build(&project, &output).unwrap_or_else(|error| panic!("{tag}: 编译失败 {error}"));
        assert!(
            result["artifacts"]
                .as_array()
                .is_some_and(|a| a.iter().any(|a| a["kind"] == "hex")),
            "{tag}: 缺少 HEX 产物"
        );
    }

    #[test]
    fn combination_matrix_builds_all_module_toggles() {
        let mut index = 0usize;
        for method in ["svpwm", "spwm"] {
            for speed in [false, true] {
                for torque in ["present", "absent"] {
                    for temperature in [0usize, 1, 2] {
                        for predriver in ["discrete", "DRV8353"] {
                            index += 1;
                            let mut doc = base_document();
                            set_method(&mut doc, method);
                            set_angle_source(&mut doc, "encoder");
                            set_torque(&mut doc, torque);
                            set_predriver(&mut doc, predriver);
                            set_temperature(&mut doc, temperature);
                            if speed {
                                enable_speed(&mut doc);
                            }
                            let tag = format!(
                                "combo-{index:03} {method} speed={speed} \
                                     torque={torque} temp={temperature} predrv={predriver}"
                            );
                            build_combination(&tag, &doc);
                        }
                    }
                }
            }
        }
        assert_eq!(index, 48, "组合数应为 48");
    }
}
