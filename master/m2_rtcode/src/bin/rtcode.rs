use std::process::ExitCode;

fn main() -> ExitCode {
    if let Some(code) = rt_shared::updates::route("rtcode", false) {
        return code;
    }
    let raw: Vec<_> = std::env::args().skip(1).collect();
    let opts = rtcode::terminal::parse("rtcode", &raw);
    if !opts.help && opts.command() == "serve" {
        rtcode::terminal::set_lang(rtcode::terminal::Lang::Zh);
    }
    if !opts.help
        && opts.command() == "serve"
        && !opts
            .args
            .iter()
            .any(|v| v == "--port" || v.starts_with("--port="))
    {
        return match rtcode::cli::run(&opts.args, None) {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{}", rt_shared::diagnostics::ascii_punctuation(&e));
                ExitCode::FAILURE
            }
        };
    }
    let result = if opts.help || matches!(opts.command(), "schema" | "version" | "") {
        let schema = rtcode::terminal::complete_schema(rtcode::cli::schema());
        opts.reference(schema.clone()).map(|v| v.unwrap_or(schema))
    } else {
        rtcode::cli::run(
            &opts.args,
            Some(&|msg| {
                if !opts.quiet {
                    eprintln!("{}", rt_shared::diagnostics::ascii_punctuation(msg));
                }
            }),
        )
        .map_err(|e| {
            if e.trim_start().starts_with(['{', '[']) {
                e
            } else {
                rt_shared::diagnostics::ascii_punctuation(&e)
            }
        })
    };
    opts.finish(result, |doc, plain| {
        rtcode::cli_format::render_cli_output(
            "rtcode",
            doc,
            rtcode::cli_format::Palette::auto(plain),
        )
    })
}
