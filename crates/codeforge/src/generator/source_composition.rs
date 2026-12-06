use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Default)]
pub struct Components {
    pub sound: bool,
    pub speed: bool,
    pub speed_difference: bool,
    pub ethercat: bool,
    pub ethercat_remote: bool,
    pub algorithm_remote: bool,
    pub distributed_control: bool,
    pub shared_memory: bool,
    pub calibration_backup: bool,
    pub flux_observer: bool,
    pub sliding_mode_observer: bool,
    pub sensorless_calibration: bool,
}

impl Components {
    fn selection(self, key: &str) -> Result<&'static str, String> {
        Ok(match key {
            "sensorless" => if self.flux_observer || self.sliding_mode_observer { "observer" } else { "none" },
            "sound" => if self.sound { "sound" } else { "none" },
            "current_observer" => {
                if self.flux_observer {
                    "flux"
                } else {
                    "none"
                }
            }
            "current_sliding_observer" => if self.sliding_mode_observer { "smo" } else { "none" },
            "calibration_observer" => {
                if self.sensorless_calibration {
                    "flux"
                } else {
                    "none"
                }
            }
            "control_feedback" => {
                if self.speed {
                    "motion"
                } else {
                    "current"
                }
            }
            "speed_feedback" => {
                if self.speed_difference {
                    "difference"
                } else {
                    "pll"
                }
            }
            "host_transport" => {
                if self.ethercat {
                    "ethercat"
                } else if self.shared_memory {
                    "shared_memory"
                } else {
                    "debug"
                }
            }
            "ethercat_execution" => {
                if self.ethercat_remote {
                    "remote"
                } else {
                    "local"
                }
            }
            "timebase" => {
                if self.shared_memory {
                    "tim5"
                } else {
                    "tim2"
                }
            }
            "algorithm_execution" => {
                if self.algorithm_remote {
                    "remote"
                } else {
                    "local"
                }
            }
            "control_entry" => {
                if self.distributed_control {
                    "distributed"
                } else {
                    "single"
                }
            }
            "calibration_storage" => {
                if self.calibration_backup {
                    "backup"
                } else {
                    "volatile"
                }
            }
            _ => return Err(format!("未知源码组合项：{key}")),
        })
    }

    pub fn report(self) -> Value {
        let mut choices = serde_json::Map::new();
        for key in [
            "sound",
            "current_observer",
            "current_sliding_observer",
            "sensorless",
            "calibration_observer",
            "control_feedback",
            "speed_feedback",
            "host_transport",
            "ethercat_execution",
            "timebase",
            "algorithm_execution",
            "control_entry",
            "calibration_storage",
        ] {
            choices.insert(key.into(), json!(self.selection(key).unwrap()));
        }
        Value::Object(choices)
    }
}

struct Slot {
    select: String,
    variants: BTreeMap<String, Option<String>>,
}

pub struct Composition {
    root: PathBuf,
    slots: BTreeMap<String, Slot>,
    components: Components,
}

impl Composition {
    pub fn open(root: &Path, manifest: &Value, components: Components) -> Result<Self, String> {
        let root = root.canonicalize().map_err(|e| e.to_string())?;
        let mut result = Self {
            root,
            slots: BTreeMap::new(),
            components,
        };
        for (name, entry) in manifest.as_object().ok_or("源码组合清单必须是对象")? {
            Self::relative(name)?;
            let select = entry["select"].as_str().ok_or("源码组合缺少选择项")?;
            components.selection(select)?;
            let mut variants = BTreeMap::new();
            for (choice, fragment) in entry["variants"]
                .as_object()
                .ok_or("源码组合缺少实现选项")?
            {
                let path = if fragment.is_null() {
                    None
                } else {
                    let path = fragment.as_str().ok_or("实现片段必须为相对路径")?;
                    result.path(path)?;
                    Some(path.into())
                };
                variants.insert(choice.clone(), path);
            }
            if !variants.contains_key(components.selection(select)?) {
                return Err(format!("源码组合 {name} 缺少选定实现"));
            }
            result.slots.insert(
                name.clone(),
                Slot {
                    select: select.into(),
                    variants,
                },
            );
        }
        Ok(result)
    }

    fn relative(path: &str) -> Result<(), String> {
        if path.is_empty()
            || Path::new(path)
                .components()
                .any(|p| !matches!(p, Component::Normal(_)))
        {
            return Err(format!("源码组合必须使用库内相对路径：{path}"));
        }
        Ok(())
    }

    fn path(&self, relative: &str) -> Result<PathBuf, String> {
        Self::relative(relative)?;
        let path = self
            .root
            .join(relative)
            .canonicalize()
            .map_err(|e| format!("源码片段 {relative}：{e}"))?;
        if !path.starts_with(&self.root) || !path.is_file() {
            return Err(format!("源码片段越出库目录：{relative}"));
        }
        Ok(path)
    }

    pub fn render(&self, relative: &str) -> Result<String, String> {
        self.expand(relative, &mut BTreeSet::new())
    }

    fn expand(&self, relative: &str, active: &mut BTreeSet<String>) -> Result<String, String> {
        if active.len() >= 64 || !active.insert(relative.into()) {
            return Err(format!("源码组合循环引用：{relative}"));
        }
        let source = std::fs::read_to_string(self.path(relative)?).map_err(|e| e.to_string())?;
        if source.contains("ABD_ENABLE_") || source.contains("ABD_ETHERCAT_REMOTE") {
            return Err(format!("模块实现必须通过源码组合选择：{relative}"));
        }
        let parent = Path::new(relative).parent().unwrap();
        let mut output = String::new();
        for line in source.lines() {
            if let Some(include) = line
                .trim()
                .strip_prefix("#include")
                .map(str::trim)
                .and_then(|s| s.strip_prefix('"'))
                .and_then(|s| s.strip_suffix('"'))
            {
                let key = parent.join(include).to_string_lossy().replace('\\', "/");
                if let Some(slot) = self.slots.get(&key) {
                    let selected = self.components.selection(&slot.select)?;
                    if let Some(fragment) =
                        slot.variants.get(selected).ok_or("源码组合缺少选定实现")?
                    {
                        output.push_str(&self.expand(fragment, active)?);
                    }
                    continue;
                }
                if include.starts_with("composition/")
                    || parent.ends_with("composition") && include.ends_with(".inc")
                {
                    return Err(format!("未登记的源码组合接口：{key}"));
                }
            }
            output.push_str(line);
            output.push('\n');
        }
        active.remove(relative);
        Ok(output)
    }
}


