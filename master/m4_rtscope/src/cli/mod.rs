mod args;
pub mod format;
mod live;
mod plot;
mod report;
mod schema;
#[cfg(test)]
mod tests;

use crate::input::table::{DataTable, load_table, slice_window};
use args::{optional_number, positive, required_option};
use live::{run_daemon_command, run_gui_command, run_tui};
use plot::run_plot;
use report::{run_analyze, run_inspect};
pub use schema::schema;
use serde_json::{Value, json};
use std::path::PathBuf;

fn load_input(args: &[String]) -> Result<(PathBuf, DataTable), String> {
    let path = PathBuf::from(required_option(args, "--input")?);
    let data = load_table(&path, positive(args, "--rate-hz")?)?;
    Ok((path, data))
}

fn window(args: &[String], time: &[f64]) -> Result<(usize, usize), String> {
    let (start, end) = slice_window(
        time,
        optional_number(args, "--from-s")?,
        optional_number(args, "--to-s")?,
    );
    if end <= start {
        return Err(crate::tr(
            "No samples found in the selected time window",
            "所选时间窗口内没有任何采样点",
        )
        .into());
    }
    Ok((start, end))
}

pub fn run(args: &[String]) -> Result<Value, String> {
    let command = args.first().map(String::as_str).unwrap_or("");
    match command {
        "" => {
            if std::io::IsTerminal::is_terminal(&std::io::stdin())
                && std::io::IsTerminal::is_terminal(&std::io::stdout())
            {
                run_tui(&[])
            } else {
                Ok(schema())
            }
        }
        "--demo" => run_tui(args),
        "schema" | "help" | "--help" | "-h" => Ok(schema()),
        "version" | "--version" | "-V" => Ok(json!({
            "tool": "rtscope",
            "version": env!("CARGO_PKG_VERSION")
        })),
        "inspect" => run_inspect(&args[1..]),
        "analyze" => run_analyze(&args[1..]),
        "plot" => run_plot(&args[1..]),
        "gui" => run_gui_command(&args[1..]),
        "daemon" => run_daemon_command(&args[1..]),
        "tui" => run_tui(&args[1..]),
        _ => Err(crate::tr_format!(
            "Unknown command \"{command}\". Run `rtscope schema` for command reference",
            "无法识别命令 \"{command}\". 运行 `rtscope schema` 查看所有可用命令与参数"
        )),
    }
}
