pub mod format;
pub mod options;
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
};

pub mod build_diagnostics;
mod language;
pub use language::{Lang, is_zh, lang, parse_lang, select_language, set_lang, tr};

pub use crate::tr_format;

#[derive(Default)]
pub struct Arguments {
    pub args: Vec<String>,
    pub json: bool,
    pub compact: bool,
    pub quiet: bool,
    pub no_color: bool,
    pub lang: Option<String>,
    pub output: Option<PathBuf>,
    pub help: bool,
    pub confirm_core_halt: bool,
}

impl Arguments {
    pub fn parse(name: &str, raw: &[String]) -> Result<Self, String> {
        let mut opts = Self::default();
        let mut input = raw.iter();
        let mut root = None;
        while let Some(arg) = input.next() {
            let (key, inline) = arg
                .split_once('=')
                .map(|(a, b)| (a, Some(b)))
                .unwrap_or((arg, None));
            let mut value = || {
                inline
                    .or_else(|| input.next().map(String::as_str))
                    .filter(|v| !v.is_empty() && !v.starts_with("--"))
                    .map(str::to_owned)
                    .ok_or_else(|| tr_format!("{key} requires a value", "{key} 缺少参数值"))
            };
            match key {
                "--output-file" => opts.output = Some(value()?.into()),
                "--lang" => opts.lang = Some(value()?),
                "--root" if name == "rtcode" => root = Some(value()?),
                _ => match arg.as_str() {
                    "--json" => opts.json = true,
                    "--compact" => {
                        opts.compact = true;
                        opts.json = true;
                    }
                    "--no-color" => opts.no_color = true,
                    "--quiet" => opts.quiet = true,
                    "--confirm-core-halt" if name == "rtlink" => opts.confirm_core_halt = true,
                    "--help" | "-h" => opts.help = true,
                    "--" => {
                        opts.args.extend(input.cloned());
                        break;
                    }
                    _ => opts.args.push(arg.clone()),
                },
            }
        }
        if opts.args.first().is_some_and(|s| s == "help") {
            opts.args.remove(0);
            opts.help = true;
        }
        if let Some(first) = opts.args.first_mut() {
            match first.as_str() {
                "--gui" => *first = "gui".into(),
                "--tui" => *first = "tui".into(),
                "--version" | "-V" => *first = "version".into(),
                _ => {}
            }
        }
        if let Some(root) = root {
            if opts.args.is_empty() {
                opts.help = true;
            }
            opts.args.extend(["--root".into(), root]);
        }
        if opts.args.is_empty() && (opts.json || opts.output.is_some()) {
            opts.help = true;
        }
        Ok(opts)
    }

    pub fn command(&self) -> &str {
        self.args.first().map(String::as_str).unwrap_or("")
    }

    pub fn reference(&self, mut schema: Value) -> Result<Option<Value>, String> {
        if self.command() == "version" && !self.help {
            return Ok(Some(
                json!({"tool":schema["tool"],"version":schema["version"]}),
            ));
        }
        if !self.help && self.command() != "schema" {
            return Ok(None);
        }
        if self.help
            && !self.command().is_empty()
            && !self.command().starts_with('-')
            && self.command() != "schema"
        {
            let list = schema["commands"]
                .as_array_mut()
                .ok_or(tr("Command list is missing", "未提供命令列表"))?;
            list.retain(|cmd| {
                cmd["name"] == self.command()
                    || cmd["aliases"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|v| v == self.command()))
            });
            if list.is_empty() {
                return Err(tr_format!(
                    "Unknown command {}",
                    "未知命令 {}",
                    self.command()
                ));
            }
            if let Some(examples) = schema["examples"].as_array_mut() {
                examples.retain(|v| {
                    v.as_str()
                        .is_some_and(|line| line.split_whitespace().nth(1) == Some(self.command()))
                });
            }
        }
        Ok(Some(schema))
    }

    pub fn finish(
        &self,
        result: Result<Value, String>,
        render: impl Fn(&Value, bool) -> String,
    ) -> ExitCode {
        let failed = result.is_err();
        let doc = result.unwrap_or_else(|err| match serde_json::from_str::<Value>(&err) {
            Ok(details) if details.is_object() || details.is_array() => {
                let validation = ["validation", "errors", "issues", "supported"]
                    .iter()
                    .any(|key| details.get(*key).is_some());
                let error = if validation {
                    "validation_failed"
                } else {
                    "operation_failed"
                };
                json!({"ok":false,"error":error,"details":details})
            }
            _ => json!({"ok":false,"error":err}),
        });
        let format = |json_mode: bool, plain: bool| -> Result<String, String> {
            if self.compact {
                return serde_json::to_string(&doc).map_err(|e| e.to_string());
            }
            if json_mode {
                return serde_json::to_string_pretty(&doc).map_err(|e| e.to_string());
            }
            if doc["commands"].is_array() {
                return Ok(help_text(&doc, plain));
            }
            if let (Some(tool), Some(version)) = (doc["tool"].as_str(), doc["version"].as_str())
                && doc.as_object().is_some_and(|m| m.len() == 2)
            {
                return Ok(format!("{tool} {version}"));
            }
            Ok(render(&doc, plain))
        };
        let write = || -> Result<(), String> {
            if let Some(path) = &self.output {
                if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                }
                let json = self.json
                    || path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
                fs::write(path, format(json, true)?).map_err(|e| e.to_string())?;
            }
            let plain = self.no_color
                || std::env::var_os("NO_COLOR").is_some()
                || !io::stdout().is_terminal();
            writeln!(io::stdout().lock(), "{}", format(self.json, plain)?).or_else(|e| {
                if e.kind() == io::ErrorKind::BrokenPipe {
                    Ok(())
                } else {
                    Err(e.to_string())
                }
            })
        };
        if let Err(err) = write() {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
        if failed {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        }
    }
}

pub fn parse(name: &str, raw: &[String]) -> Arguments {
    let opts = Arguments::parse(name, raw).unwrap_or_else(|e| {
        if raw.iter().any(|s| s == "--json" || s == "--compact") {
            println!("{}", json!({"ok":false,"error":e}));
        } else {
            eprintln!("{e}");
        }
        std::process::exit(2)
    });
    set_lang(select_language(name, opts.lang.as_deref()));
    opts
}

pub fn complete_schema(mut spec: Value) -> Value {
    if let Some(commands) = spec["commands"].as_array_mut() {
        if !commands.iter().any(|v| v["name"] == "version") {
            commands.push(json!({"name":"version","aliases":["--version","-V"],"description":tr("Show version","查看版本")}));
        }
        for command in commands {
            if let Some(name @ ("gui" | "tui")) = command["name"].as_str() {
                command["aliases"] = json!([format!("--{name}")]);
            }
        }
    }
    spec
}

pub fn help_text(v: &Value, plain: bool) -> String {
    use std::fmt::Write;
    let (a, b) = if plain {
        ("", "")
    } else {
        ("\x1b[1;36m", "\x1b[0m")
    };
    let tool = v["tool"].as_str().unwrap_or("");
    let mut out = format!(
        "{a}{tool} {}{b}  {}\n\n{a}{}{b}  {tool} <command> [options]\n       {tool} help <command>  |  {tool} -V\n",
        v["version"].as_str().unwrap_or(""),
        v["description"].as_str().unwrap_or(""),
        tr("Usage", "用法")
    );
    for (title, key, field) in [
        (tr("Commands", "命令"), "commands", "name"),
        (tr("Options", "选项"), "globalFlags", "flag"),
    ] {
        let _ = writeln!(out, "\n{a}{title}{b}");
        let list = v[key].as_array().map(Vec::as_slice).unwrap_or_default();
        let names: Vec<String> = list
            .iter()
            .map(|entry| {
                let mut name = entry[field].as_str().unwrap_or("").to_owned();
                if matches!(name.as_str(), "gui" | "tui") {
                    name = format!("{name}, --{name}");
                }
                name
            })
            .collect();
        let col_w = names
            .iter()
            .map(|n| format::display_width(n))
            .max()
            .unwrap_or(24)
            .clamp(24, 44);
        for (entry, name) in list.iter().zip(&names) {
            let pad = col_w.saturating_sub(format::display_width(name));
            let _ = writeln!(
                out,
                "  {name}{}  {}",
                " ".repeat(pad),
                entry["description"].as_str().unwrap_or("")
            );
            if key == "commands" && list.len() == 1 {
                let args = entry["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" ");
                let _ = writeln!(
                    out,
                    "  {tool} {} {args}",
                    entry["name"].as_str().unwrap_or("")
                );
                for cmd in entry["subcommands"].as_array().into_iter().flatten() {
                    let sub_name = cmd["name"].as_str().unwrap_or("");
                    let sub_pad = 22usize.saturating_sub(format::display_width(sub_name));
                    let _ = writeln!(
                        out,
                        "    {sub_name}{}  {}",
                        " ".repeat(sub_pad),
                        cmd["description"].as_str().unwrap_or("")
                    );
                }
            }
        }
    }
    let examples = v["examples"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    for (idx, line) in examples.take(6).enumerate() {
        if idx == 0 {
            let _ = writeln!(out, "\n{a}{}{b}", tr("Examples", "示例"));
        }
        let _ = writeln!(out, "  {line}");
    }
    out.trim_end().into()
}

pub fn launch_studio(exe: Option<PathBuf>, mode: &str, args: &[String]) -> Result<Value, String> {
    use std::process::{Command, Stdio};
    let name = if cfg!(windows) {
        "rtstudio.exe"
    } else {
        "rtstudio"
    };
    let program = exe
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .map(|p| p.with_file_name(name))
                .filter(|p| p.is_file())
        })
        .unwrap_or_else(|| name.into());
    #[cfg(windows)]
    let saved_handle_flags = unsafe {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetStdHandle(id: u32) -> isize;
            fn GetHandleInformation(handle: isize, flags: *mut u32) -> i32;
            fn SetHandleInformation(handle: isize, mask: u32, flags: u32) -> i32;
        }
        let mut saved = [(0isize, 0u32, false); 3];
        for (slot, id) in saved.iter_mut().zip([-10i32, -11, -12]) {
            let handle = GetStdHandle(id as u32);
            if !matches!(handle, 0 | -1) {
                let mut flags = 0u32;
                if GetHandleInformation(handle, &mut flags) != 0 && (flags & 1) != 0 {
                    SetHandleInformation(handle, 1, 0);
                    *slot = (handle, flags & 1, true);
                }
            }
        }
        saved
    };
    let spawn_res = Command::new(&program)
        .args(["--mode", mode])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    #[cfg(windows)]
    unsafe {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetHandleInformation(handle: isize, mask: u32, flags: u32) -> i32;
        }
        for (handle, flags, restore) in saved_handle_flags {
            if restore {
                SetHandleInformation(handle, 1, flags);
            }
        }
    }
    let child = spawn_res.map_err(|e| {
        tr_format!(
            "Could not start {} ({e})",
            "无法启动 {} ({e})",
            program.display()
        )
    })?;
    Ok(json!({"status":"launched","gui":"rtstudio","pid":child.id()}))
}

pub fn studio_arguments(args: &[String]) -> bool {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let (key, v) = arg
            .split_once('=')
            .map(|(k, s)| (k, Some(s)))
            .unwrap_or((arg, None));
        if !matches!(
            key,
            "--project" | "--profile" | "--workbench" | "--preset" | "--panel" | "--smoke-seconds"
        ) || v
            .or_else(|| iter.next().map(String::as_str))
            .is_none_or(|s| s.is_empty() || s.starts_with("--"))
        {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(raw: &str) -> Arguments {
        Arguments::parse(
            "rtcode",
            &raw.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        )
        .unwrap()
    }
    #[test]
    fn aliases_and_globals_work_before_or_after_the_subcommand() {
        let o = args("--compact --root foo --tui --output-file=out.json --quiet");
        assert!(o.json && o.compact && o.quiet);
        assert_eq!(o.args, ["tui", "--root", "foo"]);
        assert_eq!(args("pdo run --gui").args, ["pdo", "run", "--gui"]);
        assert_eq!(args("--gui").command(), "gui");
        assert_eq!(args("--version").command(), "version");
        assert!(Arguments::parse("rtstudio", &["--output-file".to_owned()]).is_err());
    }
    #[test]
    fn help_does_not_dispatch_the_requested_operation() {
        let schema = json!({"tool":"test","commands":[{"name":"build"},{"name":"flash"}]});
        for raw in ["help flash", "flash --help", "-h flash"] {
            let doc = args(raw).reference(schema.clone()).unwrap().unwrap();
            assert_eq!(doc["commands"].as_array().unwrap().len(), 1);
            assert_eq!(doc["commands"][0]["name"], "flash");
        }
    }
}
