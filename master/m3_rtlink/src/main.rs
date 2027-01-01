use rtlink::tool as link_cli;
use serde_json::Value;
use std::process::ExitCode;

fn schema() -> Value {
    link_cli::cli::schema()
}

fn run(args: &[String], progress: Option<&(dyn Fn(&str) + Send + Sync)>) -> Result<Value, String> {
    link_cli::cli::run(args, progress)
}

fn main() -> ExitCode {
    if let Some(code) = rt_shared::updates::route("rtlink", false) {
        return code;
    }
    let raw: Vec<_> = std::env::args().skip(1).collect();
    if raw.first().map(String::as_str) == Some("__jlink-daemon") {
        if link_cli::cli::run_daemon(&raw[1..]).is_err() {
            std::process::exit(1);
        }
        return ExitCode::SUCCESS;
    }
    if raw.first().map(String::as_str) == Some("__ethercat-daemon") {
        if link_cli::cli::run_ethercat_daemon(&raw[1..]).is_err() {
            std::process::exit(1);
        }
        return ExitCode::SUCCESS;
    }
    let opts = link_cli::terminal::parse("rtlink", &raw);
    link_cli::jlink::gate::set_enabled(true);
    if opts.command() == "connect" && opts.confirm_core_halt {
        link_cli::jlink::gate::acknowledge();
    }
    let result = if opts.help || matches!(opts.command(), "schema" | "version" | "") {
        let schema = link_cli::terminal::complete_schema(schema());
        opts.reference(schema.clone()).map(|v| v.unwrap_or(schema))
    } else {
        let args = opts.args.clone();
        run(
            &args,
            Some(&|msg| {
                if !opts.quiet {
                    eprintln!("{}", link_cli::diagnostics::ascii_punctuation(msg));
                }
            }),
        )
        .map_err(|e| link_cli::diagnostics::ascii_punctuation(&e))
    };
    opts.finish(result, |doc, plain| {
        let palette = link_cli::cli_format::Palette::auto(plain);
        link_cli::cli_format::render_cli_output("rtlink", doc, palette)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_contains_only_universal_link_commands() {
        let schema = schema();
        let entries = schema["commands"].as_array().unwrap();
        let count = |name: &str| entries.iter().filter(|entry| entry["name"] == name).count();
        assert_eq!(count("connect"), 1);
        assert_eq!(count("discover"), 1);
        assert_eq!(count("sdo"), 1);
        assert_eq!(count("pdo"), 1);
        for non_link in ["records", "diagnostics", "daemon", "sound", "ota"] {
            assert_eq!(count(non_link), 0);
        }
    }
}
