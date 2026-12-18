use rtscope_cli as rtscope;
use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(feature = "workbench")]
    if let Some(code) = actuator_updates::route("rtscope", false) {
        return code;
    }
    let raw: Vec<_> = std::env::args().skip(1).collect();
    let opts = rtscope::terminal::parse("rtscope", &raw);
    let result = if opts.help || matches!(opts.command(), "schema" | "version") {
        let schema = rtscope::terminal::complete_schema(rtscope::cli::schema());
        opts.reference(schema.clone()).map(|v| v.unwrap_or(schema))
    } else {
        let args = opts.args.clone();
        rtscope::cli::run(&args).map_err(|e| rtscope::ascii_punctuation(&e))
    };
    opts.finish(result, |doc, plain| {
        rtscope::cli::format::render_cli_output(
            "rtscope",
            doc,
            rtscope::cli::format::Palette::auto(plain),
        )
    })
}
