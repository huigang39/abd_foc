use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Default)]
pub struct Components {
    pub sound: bool,
    pub velocity: bool,
    pub velocity_difference: bool,
    pub ethercat: bool,
    pub ethercat_remote: bool,
    pub algorithm_remote: bool,
    pub distributed_control: bool,
    pub shared_memory: bool,
    pub timebase_tim5: bool,
    pub canfd: bool,
    pub calibration_backup: bool,
    pub flux_observer: bool,
    pub sliding_mode_observer: bool,
    pub sensorless_calibration: bool,
    pub profiling: bool,
    pub event_log: bool,
}

impl Components {
    fn selection(self, key: &str) -> Result<&'static str, String> {
        Ok(match key {
            "sensorless" => {
                if self.flux_observer || self.sliding_mode_observer {
                    "observer"
                } else {
                    "none"
                }
            }
            "sound" => {
                if self.sound {
                    "sound"
                } else {
                    "none"
                }
            }
            "current_observer" => {
                if self.flux_observer {
                    "flux"
                } else {
                    "none"
                }
            }
            "current_sliding_observer" => {
                if self.sliding_mode_observer {
                    "smo"
                } else {
                    "none"
                }
            }
            "calibration_observer" => {
                if self.sensorless_calibration {
                    "flux"
                } else {
                    "none"
                }
            }
            "control_feedback" => {
                if self.velocity {
                    "motion"
                } else {
                    "current"
                }
            }
            "velocity_feedback" => {
                if self.velocity_difference {
                    "difference"
                } else {
                    "pll"
                }
            }
            "host_transport" => {
                if self.ethercat && self.canfd {
                    "ethercat_canfd"
                } else if self.ethercat {
                    "ethercat"
                } else if self.shared_memory {
                    "shared_memory"
                } else if self.canfd {
                    "canfd"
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
                if self.timebase_tim5 {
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
            "profiling" => {
                if self.profiling {
                    "enabled"
                } else {
                    "none"
                }
            }
            "event_log" => {
                if self.event_log {
                    "enabled"
                } else {
                    "none"
                }
            }
            _ => {
                return Err(crate::terminal::tr_format!(
                    "Unknown source selector {key} in slave/library.json",
                    "未知源码组合项: {key}"
                ));
            }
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
            "velocity_feedback",
            "host_transport",
            "ethercat_execution",
            "timebase",
            "algorithm_execution",
            "control_entry",
            "calibration_storage",
            "profiling",
            "event_log",
        ] {
            choices.insert(key.into(), json!(self.selection(key).unwrap()));
        }
        Value::Object(choices)
    }
}

pub(crate) fn fragments<'a>(
    name: &str,
    choice: &str,
    value: &'a Value,
) -> Result<Vec<&'a str>, String> {
    let entries = match value {
        Value::Null => return Ok(Vec::new()),
        Value::Array(values) if !values.is_empty() => values.as_slice(),
        Value::Array(_) => {
            return Err(crate::terminal::tr_format!(
                "The source list for {choice} is empty.\nIn slave/library.json, provide source paths or use null to omit this variant.\n{name}",
                "{choice} 的源码列表为空.\n请在 slave/library.json 中填写源码路径, 无需源码时使用 null.\n{name}"
            ));
        }
        _ => std::slice::from_ref(value),
    };
    entries.iter().enumerate().map(|(index, item)| {
            item.as_str().filter(|path| !path.trim().is_empty()).ok_or_else(|| {
                let n = index + 1;
                crate::terminal::tr_format!(
                    "Source path {n} for {choice} is invalid.\nIn slave/library.json, specify a nonempty path relative to codebase/.\n{name}",
                    "{choice} 的第 {n} 项源码路径无效.\n请在 slave/library.json 中填写相对于 codebase/ 的文件路径.\n{name}"
                )
            })
        }).collect()
}

pub struct Composition {
    root: PathBuf,
    slots: BTreeMap<String, Vec<String>>,
}

impl Composition {
    pub fn open(root: &Path, manifest: &Value, components: Components) -> Result<Self, String> {
        let root = root.canonicalize().map_err(|e| e.to_string())?;
        let mut result = Self {
            root,
            slots: BTreeMap::new(),
        };
        for (name, entry) in manifest.as_object().ok_or(crate::terminal::tr(
            "The composition section of slave/library.json must be an object.",
            "源码组合清单必须是对象",
        ))? {
            Self::relative(name)?;
            let select = entry["select"].as_str().ok_or(crate::terminal::tr(
                "Missing selector for a source variant.",
                "源码组合缺少选择项",
            ))?;
            let selected = components.selection(select)?;
            let mut selected_paths = None;
            for (choice, fragment) in entry["variants"].as_object().ok_or(crate::terminal::tr(
                "Missing source variants.",
                "源码组合缺少实现选项",
            ))? {
                let paths = fragments(name, choice, fragment)?;
                for path in &paths {
                    result.path(path)?;
                }
                if choice == selected {
                    selected_paths = Some(paths.into_iter().map(str::to_owned).collect());
                }
            }
            result.slots.insert(
                name.clone(),
                selected_paths.ok_or_else(|| {
                    crate::terminal::tr_format!(
                        "Missing selected source variant for {name}",
                        "源码组合 {name} 缺少选定实现"
                    )
                })?,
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
            return Err(crate::terminal::tr_format!(
                "Specify a source path relative to codebase/: {path}",
                "源码组合必须使用库内相对路径: {path}"
            ));
        }
        Ok(())
    }

    fn path(&self, relative: &str) -> Result<PathBuf, String> {
        Self::relative(relative)?;
        let path = self.root.join(relative).canonicalize().map_err(|e| {
            crate::terminal::tr_format!(
                "Cannot open source fragment {relative}: {e}",
                "无法打开源码片段 {relative}: {e}"
            )
        })?;
        if !path.starts_with(&self.root) || !path.is_file() {
            return Err(crate::terminal::tr_format!(
                "Path must name a file under codebase/: {relative}",
                "源码片段越出库目录: {relative}"
            ));
        }
        Ok(path)
    }

    pub fn render(&self, relative: &str) -> Result<String, String> {
        self.expand(relative, &mut BTreeSet::new())
    }

    fn brace_delta(line: &str) -> isize {
        let bytes = line.as_bytes();
        let mut i = 0;
        let mut delta = 0isize;
        while i < bytes.len() {
            match bytes[i] {
                b'"' | b'\'' => {
                    let quote = bytes[i];
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == b'\\' {
                            i += 2;
                            continue;
                        }
                        if bytes[i] == quote {
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
                b'{' => delta += 1,
                b'}' => delta -= 1,
                _ => {}
            }
            i += 1;
        }
        delta
    }

    fn indent_fragment(expanded: &str, depth: usize) -> String {
        if depth == 0 {
            return expanded.to_owned();
        }
        let min_indent = expanded
            .lines()
            .filter(|l| {
                let t = l.trim_start();
                !t.is_empty() && !t.starts_with('#')
            })
            .map(|l| l.len() - l.trim_start().len())
            .min();
        if min_indent != Some(0) {
            return expanded.to_owned();
        }
        let prefix = "    ".repeat(depth);
        let mut out = String::with_capacity(expanded.len() + prefix.len() * 4);
        for line in expanded.lines() {
            let trimmed = line.trim_start();
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                out.push_str(&prefix);
            }
            out.push_str(line);
            out.push('\n');
        }
        out
    }

    fn expand(&self, relative: &str, active: &mut BTreeSet<String>) -> Result<String, String> {
        if active.len() >= 64 || !active.insert(relative.into()) {
            return Err(crate::terminal::tr_format!(
                "Circular source include at {relative}",
                "源码组合循环引用: {relative}"
            ));
        }
        let source = std::fs::read_to_string(self.path(relative)?).map_err(|e| e.to_string())?;
        let parent = Path::new(relative).parent().unwrap();
        let mut output = String::new();
        let mut depth = 0usize;
        for line in source.lines() {
            if let Some(include) = line
                .trim()
                .strip_prefix("#include")
                .map(str::trim)
                .and_then(|s| s.strip_prefix('"'))
                .and_then(|s| s.strip_suffix('"'))
            {
                let key = parent.join(include).to_string_lossy().replace('\\', "/");
                if let Some(paths) = self.slots.get(&key) {
                    for fragment in paths {
                        let expanded = self.expand(fragment, active)?;
                        let indent_depth = depth;
                        for frag_line in expanded.lines() {
                            depth = depth.saturating_add_signed(Self::brace_delta(frag_line));
                        }
                        output.push_str(&Self::indent_fragment(&expanded, indent_depth));
                    }
                    continue;
                }
                if include.starts_with("composition/")
                    || parent.ends_with("composition") && include.ends_with(".inc")
                {
                    return Err(crate::terminal::tr_format!(
                        "Missing source composition entry for {key}",
                        "未登记的源码组合接口: {key}"
                    ));
                }
            }
            output.push_str(line);
            output.push('\n');
            depth = depth.saturating_add_signed(Self::brace_delta(line));
        }
        active.remove(relative);
        Ok(output)
    }
}
