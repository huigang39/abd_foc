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
    args.iter()
        .filter(|arg| !matches!(arg.as_str(), "--json" | "--compact" | "--no-color"))
        .cloned()
        .collect()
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
            rtcode::cli_format::render_cli_output(
                "rtcode",
                value,
                rtcode::cli_format::Palette { color: false },
            )
        };
        std::fs::write(path, file_text.as_bytes()).map_err(|error| error.to_string())?;
    }
    let rendered = if compact {
        serde_json::to_string(value).map_err(|error| error.to_string())?
    } else if json_mode {
        serde_json::to_string_pretty(value).map_err(|error| error.to_string())?
    } else {
        rtcode::cli_format::render_cli_output(
            "rtcode",
            value,
            rtcode::cli_format::Palette::auto(no_color),
        )
    };
    println!("{rendered}");
    Ok(())
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let json_mode = raw_args.iter().any(|arg| arg == "--json");
    let compact = raw_args.iter().any(|arg| arg == "--compact");
    let no_color = raw_args.iter().any(|arg| arg == "--no-color");
    let quiet = raw_args.iter().any(|arg| arg == "--quiet");
    let output_file = find_option(&raw_args, "--output-file");
    let args = strip_format_flags(&raw_args);
    if args.first().map(String::as_str) == Some("serve") && find_option(&args, "--port").is_none() {
        if let Err(error) = rtcode::cli::run(&args, None) {
            eprintln!("{}", rtcode::core_diagnostics::ascii_punctuation(&error));
            std::process::exit(1);
        }
        return;
    }
    let progress = |message: &str| {
        if !quiet {
            eprintln!("{}", rtcode::core_diagnostics::ascii_punctuation(message));
        }
    };
    match rtcode::cli::run(&args, Some(&progress)) {
        Ok(value) => {
            if let Err(error) = emit(&value, json_mode, compact, no_color, output_file.as_deref()) {
                eprintln!("{}", rtcode::core_diagnostics::ascii_punctuation(&error));
                std::process::exit(1);
            }
        }
        Err(error) => {
            let payload = match serde_json::from_str::<serde_json::Value>(&error) {
                Ok(parsed) => {
                    serde_json::json!({"ok": false, "error": "validation_failed", "details": parsed})
                }
                Err(_) => serde_json::json!({
                    "ok": false,
                    "error": rtcode::core_diagnostics::ascii_punctuation(&error)
                }),
            };
            let _ = emit(&payload, json_mode, compact, no_color, output_file.as_deref());
            std::process::exit(1);
        }
    }
}
