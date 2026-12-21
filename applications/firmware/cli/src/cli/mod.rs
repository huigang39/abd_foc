pub mod format;

use actuator_firmware::commands;
use rt_shared::terminal::{self, tr};
use serde_json::{Value, json};

pub use commands::resolve_root;
pub use rt_shared::terminal::options::find_option;

pub fn schema() -> Value {
    let mut schema = commands::schema();
    let commands = schema["commands"].as_array_mut().unwrap();
    commands.extend([
        json!({"name":"tui","args":["[--project <file>]","[--root <dir>]","[--output <dir>]"],"description":tr("Browse, inspect, generate and build projects in the terminal", "终端工程浏览, 配置检查, 源码生成与构建")}),
        json!({"name":"gui","args":["[--project <file>]","[--workbench <file>]"],"description":tr("Open the RTStudio configuration workspace", "打开 rtstudio 的配置页面")}),
    ]);
    schema
}

pub fn run(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    match args.first().map(String::as_str).unwrap_or("") {
        "" | "schema" | "help" | "--help" | "-h" => Ok(schema()),
        "tui" => crate::tui::run(&args[1..]),
        "gui" => {
            let mut options = Vec::new();
            for key in ["--project", "--workbench", "--panel", "--smoke-seconds"] {
                if let Some(v) = find_option(args, key) {
                    options.extend([key.to_owned(), v]);
                }
            }
            terminal::launch_studio(None, "configure", &options)
        }
        _ => commands::run_command(args, progress),
    }
}
