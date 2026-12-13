pub mod source_composition {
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
        pub canfd: bool,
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
                _ => return Err(crate::terminal::tr_format!("Unknown source selector {key} in codebase/library.json", "未知源码组合项: {key}")),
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

    pub(crate) fn fragments<'a>(
        name: &str,
        choice: &str,
        value: &'a Value,
    ) -> Result<Vec<&'a str>, String> {
        let entries = match value {
            Value::Null => return Ok(Vec::new()),
            Value::Array(values) if !values.is_empty() => values.as_slice(),
            Value::Array(_) => return Err(crate::terminal::tr_format!(
                "The source list for {choice} is empty.\nIn codebase/library.json, provide source paths or use null to omit this variant.\n{name}",
                "{choice} 的源码列表为空。\n请在 codebase/library.json 中填写源码路径，无需源码时使用 null。\n{name}"
            )),
            _ => std::slice::from_ref(value),
        };
        entries.iter().enumerate().map(|(index, item)| {
            item.as_str().filter(|path| !path.trim().is_empty()).ok_or_else(|| {
                let n = index + 1;
                crate::terminal::tr_format!(
                    "Source path {n} for {choice} is invalid.\nIn codebase/library.json, specify a nonempty path relative to codebase/.\n{name}",
                    "{choice} 的第 {n} 项源码路径无效。\n请在 codebase/library.json 中填写相对于 codebase/ 的文件路径。\n{name}"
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
            for (name, entry) in manifest.as_object().ok_or(crate::terminal::tr("The composition section of codebase/library.json must be an object.", "源码组合清单必须是对象"))? {
                Self::relative(name)?;
                let select = entry["select"].as_str().ok_or(crate::terminal::tr("Missing selector for a source variant.", "源码组合缺少选择项"))?;
                let selected = components.selection(select)?;
                let mut selected_paths = None;
                for (choice, fragment) in entry["variants"]
                    .as_object()
                    .ok_or(crate::terminal::tr("Missing source variants.", "源码组合缺少实现选项"))?
                {
                    let paths = fragments(name,choice,fragment)?;
                    for path in &paths {
                        result.path(path)?;
                    }
                    if choice == selected {
                        selected_paths = Some(paths.into_iter().map(str::to_owned).collect());
                    }
                }
                result.slots.insert(name.clone(), selected_paths.ok_or_else(|| crate::terminal::tr_format!("Missing selected source variant for {name}", "源码组合 {name} 缺少选定实现"))?);
            }
            Ok(result)
        }

        fn relative(path: &str) -> Result<(), String> {
            if path.is_empty()
                || Path::new(path)
                    .components()
                    .any(|p| !matches!(p, Component::Normal(_)))
            {
                return Err(crate::terminal::tr_format!("Specify a source path relative to codebase/: {path}", "源码组合必须使用库内相对路径: {path}"));
            }
            Ok(())
        }

        fn path(&self, relative: &str) -> Result<PathBuf, String> {
            Self::relative(relative)?;
            let path = self
                .root
                .join(relative)
                .canonicalize()
                .map_err(|e| crate::terminal::tr_format!("Cannot open source fragment {relative}: {e}", "无法打开源码片段 {relative}: {e}"))?;
            if !path.starts_with(&self.root) || !path.is_file() {
                return Err(crate::terminal::tr_format!("Path must name a file under codebase/: {relative}", "源码片段越出库目录: {relative}"));
            }
            Ok(path)
        }

        pub fn render(&self, relative: &str) -> Result<String, String> {
            self.expand(relative, &mut BTreeSet::new())
        }

        fn expand(&self, relative: &str, active: &mut BTreeSet<String>) -> Result<String, String> {
            if active.len() >= 64 || !active.insert(relative.into()) {
                return Err(crate::terminal::tr_format!("Circular source include at {relative}", "源码组合循环引用: {relative}"));
            }
            let source = std::fs::read_to_string(self.path(relative)?).map_err(|e| e.to_string())?;
            if source.contains("ABD_ENABLE_") || source.contains("ABD_ETHERCAT_REMOTE") {
                return Err(crate::terminal::tr_format!("Select module implementations through the manifest for {relative}", "模块实现必须通过源码组合选择: {relative}"));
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
                    if let Some(paths) = self.slots.get(&key) {
                        for fragment in paths {
                            output.push_str(&self.expand(fragment, active)?);
                        }
                        continue;
                    }
                    if include.starts_with("composition/")
                        || parent.ends_with("composition") && include.ends_with(".inc")
                    {
                        return Err(crate::terminal::tr_format!("Missing source composition entry for {key}", "未登记的源码组合接口: {key}"));
                    }
                }
                output.push_str(line);
                output.push('\n');
            }
            active.remove(relative);
            Ok(output)
        }
    }


}

pub(crate) mod source_inventory {
    use crate::generator::{array, text, write_json};
    use serde_json::{Value, json};
    use std::{
        collections::BTreeSet,
        path::{Path, PathBuf},
    };

    fn source_path(file: &Value, firmware: &Path) -> Option<PathBuf> {
        let path = Path::new(text(&file["path"])).canonicalize().ok()?;
        (path.starts_with(firmware)
            && path.is_file()
            && (matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("c" | "h" | "s" | "ld" | "sct" | "inc")
            ) || path
                .file_name()
                .is_some_and(|name| name == "configuration.json")))
        .then_some(path)
    }

    pub(crate) fn reconcile(root: &Path, files: &[Value]) -> Result<(), String> {
        let firmware = root
            .join("firmware")
            .canonicalize()
            .map_err(|e| e.to_string())?;
        let inventory = root.join("build/reports/source-inventory.json");
        let current: BTreeSet<_> = files
            .iter()
            .filter_map(|f| source_path(f, &firmware))
            .collect();

        for previous in [inventory.clone(), root.join("build/reports/manifest.json")]
            .into_iter()
            .filter(|path| path.is_file())
        {
            let previous: Value =
                serde_json::from_slice(&std::fs::read(previous).map_err(|e| e.to_string())?)
                    .map_err(|e| format!("旧生成文件清单无效: {e}"))?;
            for file in array(&previous["generatedFiles"]) {
                let Some(path) = source_path(file, &firmware) else {
                    continue;
                };
                if current.contains(&path) {
                    continue;
                }
                std::fs::remove_file(&path)
                    .map_err(|e| format!("无法移除旧生成文件 {}: {e}", path.display()))?;

                let mut parent = path.parent();
                while let Some(directory) =
                    parent.filter(|p| *p != firmware && p.starts_with(&firmware))
                {
                    if std::fs::remove_dir(directory).is_err() {
                        break;
                    }
                    parent = directory.parent();
                }
            }
        }
        write_json(
            &inventory,
            &json!({"schemaVersion":1,"generatedFiles":current.iter().map(|p| json!({"path":p})).collect::<Vec<_>>()}),
        )
    }


}

pub(crate) mod source_render {
    use crate::generator::{text, write};
    use serde_json::{Value, json};
    use std::path::Path;

    pub(crate) fn header_spacing(source: &str) -> String {
        let mut lines: Vec<_> = source.lines().collect();
        let Some(open) = lines.iter().position(|line| line.trim().starts_with("#ifndef ")) else {
            return source.to_owned();
        };
        let guard = lines[open].trim().trim_start_matches("#ifndef ").trim();
        let Some(define) = lines.iter().enumerate().skip(open + 1)
            .find_map(|(i, line)| (!line.trim().is_empty()).then_some(i)) else {
            return source.to_owned();
        };
        if lines[define].trim() != format!("#define {guard}") {
            return source.to_owned();
        }
        if lines.get(define + 1).is_some_and(|line| !line.trim().is_empty()) {
            lines.insert(define + 1, "");
        }
        if let Some(close) = lines.iter().rposition(|line| !line.trim().is_empty())
            && lines[close].trim().starts_with("#endif")
            && close > 0 && !lines[close - 1].trim().is_empty() {
            lines.insert(close, "");
        }
        let mut result = lines.join("\n");
        result.push('\n');
        result
    }

    fn render(source: &str) -> Result<String, String> {
        let (source, _) = without_comments(source)?;
        if source.contains("ABD_ENABLE_") || source.contains("ABD_ETHERCAT_REMOTE") {
            return Err("Module switches must be resolved by source composition".into());
        }
        Ok(spacing(&source))
    }

    fn spacing(source: &str) -> String {
        let mut result = String::new();
        let mut blank = false;
        for line in source.lines() {
            let line = line.trim_end();
            if line.is_empty() && (blank || result.is_empty()) {
                continue;
            }
            blank = line.is_empty();
            result.push_str(line);
            result.push('\n');
        }
        result.truncate(result.trim_end_matches('\n').len());
        if !result.is_empty() {
            result.push('\n');
        }
        result
    }

    fn without_comments(source: &str) -> Result<(String, Vec<String>), String> {
        let source = source.replace("\r\n", "\n");
        let bytes = source.as_bytes();
        let mut output = Vec::with_capacity(bytes.len());
        let mut notices = Vec::new();
        let mut index = 0;
        while index < bytes.len() {
            let start = index;
            if matches!(bytes[index], b'\'' | b'"') {
                let quote = bytes[index];
                output.push(quote);
                index += 1;
                loop {
                    let byte = *bytes.get(index).ok_or("源码字符串或字符没有闭合")?;
                    output.push(byte);
                    index += 1;
                    if byte == b'\\' {
                        output.push(*bytes.get(index).ok_or("源码转义字符不完整")?);
                        index += 1;
                    } else if byte == quote {
                        break;
                    }
                }
            } else if bytes[index..].starts_with(b"/*") {
                index += 2;
                output.push(b' ');
                while !bytes[index..].starts_with(b"*/") {
                    let byte = *bytes.get(index).ok_or("源码块注释没有闭合")?;
                    if byte == b'\n' {
                        output.push(b'\n');
                    }
                    index += 1;
                }
                index += 2;
                let comment = &source[start..index];
                if comment.contains("Copyright") || comment.contains("SPDX-License-Identifier") {
                    notices.push(comment.to_owned());
                }
            } else if bytes[index..].starts_with(b"//") {
                index += 2;
                output.push(b' ');
                while index < bytes.len() {
                    if bytes[index..].starts_with(b"\\\n") {
                        index += 2;
                    } else if bytes[index] == b'\n' {
                        break;
                    } else {
                        index += 1;
                    }
                }
                let comment = &source[start..index];
                if comment.contains("Copyright") || comment.contains("SPDX-License-Identifier") {
                    notices.push(comment.to_owned());
                }
            } else {
                output.push(bytes[index]);
                index += 1;
            }
        }
        Ok((
            String::from_utf8(output).map_err(|e| e.to_string())?,
            notices,
        ))
    }

    pub(crate) fn finish(
        root: &Path,
        files: &mut Vec<Value>,
        initial_notices: &str,
    ) -> Result<(), String> {
        let mut notices = initial_notices.to_owned();
        for file in files
            .iter()
            .filter(|file| matches!(text(&file["kind"]), "c" | "h" | "inc" | "ld" | "sct"))
        {
            let path = Path::new(text(&file["path"]));
            let source = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let rendered = render(&source).map_err(|e| format!("{}: {e}", path.display()))?;
            let (_, declarations) = without_comments(&source)?;
            if !declarations.is_empty() {
                let relative = path.strip_prefix(root).map_err(|e| e.to_string())?;
                notices.push_str(&format!(
                    "{}\n\n{}\n\n",
                    relative.display(),
                    declarations.join("\n\n")
                ));
            }
            write(path, rendered)?;
        }
        if !notices.is_empty() {
            let path = root.join("firmware/LICENSE.txt");
            write(&path, notices)?;
            files.push(json!({"moduleId":"documentation","title":"源码许可声明","kind":"txt","path":path,"primary":false}));
        }
        Ok(())
    }


}
