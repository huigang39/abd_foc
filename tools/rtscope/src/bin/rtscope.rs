fn find_option(args: &[String], name: &str) -> Option<String> {
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            return args.get(index + 1).cloned();
        }
        if let Some(rest) = args[index].strip_prefix(name)
            && let Some(value) = rest.strip_prefix('=')
        {
            return Some(value.to_owned());
        }
        index += 1;
    }
    None
}

fn strip_format_flags(args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if matches!(arg, "--json" | "--compact" | "--no-color") {
            i += 1;
            continue;
        }
        if arg == "--lang" {
            i += 2;
            continue;
        }
        if arg.starts_with("--lang=") {
            i += 1;
            continue;
        }
        out.push(args[i].clone());
        i += 1;
    }
    out
}

fn emit(
    value: &serde_json::Value,
    json_mode: bool,
    compact: bool,
    no_color: bool,
    output_file: Option<&str>,
) -> Result<(), String> {
    if let Some(path) = output_file {
        if let Some(parent) = std::path::Path::new(path).parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let file_is_json = json_mode
            || compact
            || std::path::Path::new(path)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
        let file_text = if compact {
            serde_json::to_string(value).map_err(|error| error.to_string())?
        } else if file_is_json {
            serde_json::to_string_pretty(value).map_err(|error| error.to_string())?
        } else {
            rtscope::cli_format::render_cli_output(
                "rtscope",
                value,
                rtscope::cli_format::Palette { color: false },
            )
        };
        std::fs::write(path, file_text.as_bytes()).map_err(|error| error.to_string())?;
    }
    let rendered = if compact {
        serde_json::to_string(value).map_err(|error| error.to_string())?
    } else if json_mode {
        serde_json::to_string_pretty(value).map_err(|error| error.to_string())?
    } else {
        rtscope::cli_format::render_cli_output(
            "rtscope",
            value,
            rtscope::cli_format::Palette::auto(no_color),
        )
    };
    println!("{rendered}");
    Ok(())
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let chosen_lang = find_option(&raw_args, "--lang")
        .or_else(|| std::env::var("RTSCOPE_LANG").ok())
        .map(|s| rtscope::parse_lang(&s))
        .unwrap_or(rtscope::Lang::En);
    rtscope::set_lang(chosen_lang);
    let json_mode = raw_args.iter().any(|arg| arg == "--json");
    let compact = raw_args.iter().any(|arg| arg == "--compact");
    let no_color = raw_args.iter().any(|arg| arg == "--no-color");
    let output_file = find_option(&raw_args, "--output-file");
    let mut args = strip_format_flags(&raw_args);
    if (json_mode || compact) && args.is_empty() {
        args.push("schema".into());
    }
    match rtscope::cli::run(&args) {
        Ok(value) => {
            if let Err(error) = emit(&value, json_mode, compact, no_color, output_file.as_deref()) {
                eprintln!("{}", rtscope::ascii_punctuation(&error));
                std::process::exit(1);
            }
        }
        Err(error) => {
            let payload = serde_json::json!({"ok": false, "error": rtscope::ascii_punctuation(&error)});
            let _ = emit(&payload, json_mode, compact, no_color, output_file.as_deref());
            std::process::exit(1);
        }
    }
}
