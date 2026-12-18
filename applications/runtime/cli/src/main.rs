use rtlink_cli as rtlink;
use serde_json::Value;
use std::process::ExitCode;

fn schema() -> Value {
    let schema = rtlink::cli::schema();
    #[cfg(feature = "workbench")]
    let schema = {
        let mut doc = schema;
        doc["commands"]
            .as_array_mut()
            .unwrap()
            .extend(actuator_runtime::commands::schema());
        doc
    };
    schema
}

fn run(args: &[String], progress: Option<&(dyn Fn(&str) + Send + Sync)>) -> Result<Value, String> {
    #[cfg(feature = "workbench")]
    if let Some(command) = args.first()
        && let Some(result) = actuator_runtime::commands::run(command, args)
    {
        return result;
    }
    rtlink::cli::run(args, progress)
}

fn main() -> ExitCode {
    #[cfg(feature = "workbench")]
    if let Some(code) = actuator_updates::route("rtlink", false) {
        return code;
    }
    let raw: Vec<_> = std::env::args().skip(1).collect();
    if raw.first().map(String::as_str) == Some("__jlink-daemon") {
        if rtlink::cli::run_daemon(&raw[1..]).is_err() {
            std::process::exit(1);
        }
        return ExitCode::SUCCESS;
    }
    if raw.first().map(String::as_str) == Some("__ethercat-daemon") {
        if rtlink::cli::run_ethercat_daemon(&raw[1..]).is_err() {
            std::process::exit(1);
        }
        return ExitCode::SUCCESS;
    }
    let opts = rtlink::terminal::parse("rtlink", &raw);
    if opts.command() != "daemon" {
        rtlink::jlink::gate::set_enabled(true);
    }
    if opts.command() == "connect" && opts.confirm_core_halt {
        rtlink::jlink::gate::acknowledge();
    }
    let result = if opts.help || matches!(opts.command(), "schema" | "version" | "") {
        let schema = rtlink::terminal::complete_schema(schema());
        opts.reference(schema.clone()).map(|v| v.unwrap_or(schema))
    } else {
        let args = opts.args.clone();
        run(
            &args,
            Some(&|msg| {
                if !opts.quiet {
                    eprintln!("{}", rtlink::diagnostics::ascii_punctuation(msg));
                }
            }),
        )
        .map_err(|e| rtlink::diagnostics::ascii_punctuation(&e))
    };
    opts.finish(result, |doc, plain| {
        rtlink::cli_format::render_cli_output(
            "rtlink",
            doc,
            rtlink::cli_format::Palette::auto(plain),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_matches_enabled_commands() {
        let schema = schema();
        let entries = schema["commands"].as_array().unwrap();
        let count = |name: &str| entries.iter().filter(|entry| entry["name"] == name).count();
        assert_eq!(count("connect"), 1);
        for command in ["records", "daemon", "midi"] {
            assert_eq!(count(command), usize::from(cfg!(feature = "workbench")));
        }
    }
}
