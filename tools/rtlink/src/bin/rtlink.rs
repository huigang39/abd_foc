use std::process::ExitCode;

fn main() -> ExitCode {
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
        let schema = rtlink::terminal::complete_schema(rtlink::cli::schema());
        opts.reference(schema.clone()).map(|v| v.unwrap_or(schema))
    } else {
        let args = opts.args.clone();
        rtlink::cli::run(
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
