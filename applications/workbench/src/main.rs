#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod connection;
mod diagnostics;
mod panels;
mod registration;

#[cfg(test)]
#[path = "../../../tests/support/project_profiles.rs"]
mod project_profiles;
#[cfg(test)]
mod tests;
use nsh_core::{
    desktop::{MainWindowOptions, TitleBarOptions, TitleBarStyle},
    element::Root,
    geometry::{Size, px},
    platform::Appearance,
};
use registration::install;
use rtstudio_ui::shell::{LaunchConfig, StudioApp, StudioAppProps, set_launch_config};
use std::path::PathBuf;

fn find_option(args: &[String], name: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == name {
            return args.get(i + 1).cloned();
        }
        if let Some(rest) = args[i].strip_prefix(name)
            && let Some(val) = rest.strip_prefix('=')
        {
            return Some(val.to_owned());
        }
        i += 1;
    }
    None
}

fn parse_launch_config(args: &[String]) -> LaunchConfig {
    let initial_mode = if args
        .iter()
        .any(|a| a == "--preview-scope" || a == "--scope")
    {
        Some("scope".into())
    } else if args.iter().any(|a| a == "--operate") {
        Some("operate".into())
    } else {
        find_option(args, "--mode")
    };
    let workbench_path = find_option(args, "--workbench")
        .map(PathBuf::from)
        .or_else(|| {
            args.iter()
                .find(|a| !a.starts_with('-') && a.ends_with(".rtstudio.json"))
                .map(PathBuf::from)
        });
    let project_path = find_option(args, "--project")
        .filter(|s| !s.ends_with(".rtstudio.json"))
        .or_else(|| {
            args.first()
                .filter(|s| s.ends_with(".rtcode.json"))
                .cloned()
        })
        .map(PathBuf::from);
    let profile_path = find_option(args, "--profile").map(PathBuf::from);
    let initial_preset = find_option(args, "--preset");
    let initial_panel = find_option(args, "--panel");
    let initial_open_menu = find_option(args, "--open-menu");
    let smoke_seconds = find_option(args, "--smoke-seconds").and_then(|s| s.parse::<f64>().ok());

    LaunchConfig {
        initial_mode,
        initial_preset,
        initial_panel,
        initial_open_menu,
        workbench_path,
        project_path,
        profile_path,
        smoke_seconds,
        orchestrator: None,
    }
}

fn build_root(config: LaunchConfig) -> Root {
    set_launch_config(config);
    let mut tb = TitleBarOptions::default();
    tb.style = TitleBarStyle::Hidden;
    tb.height = Some(px(44.0));

    let mut mw = MainWindowOptions::default();
    mw.default_size = Some(Size::new(px(1380.0), px(860.0)));
    mw.attributes.title_bar = Some(tb);
    mw.attributes.min_size = Some(Some(Size::new(px(1020.0), px(660.0))));

    let mut root = Root::new::<StudioApp>(StudioAppProps::default)
        .app_id("dev.rtstudio.app")
        .appearance(Appearance::System)
        .font(include_bytes!("../../../assets/fonts/Digital-7-Mono.ttf").as_slice())
        .main_window(mw);
    if let Ok(toks) = nsh_base::tokens_of(Some(rtstudio_ui::theme::GALLERY_THEME_JSON)) {
        root = root.tokens(toks);
    }
    root
}

#[cfg(windows)]
fn launch(config: LaunchConfig) -> std::process::ExitCode {
    use nsh_platform_windows::{
        AppOptions, AppSource, Appearance as WinAppearance, Limits, run_app,
    };

    let root = build_root(config);
    let options = AppOptions {
        app_id: "dev.rtstudio.app".into(),
        title: "rtstudio".into(),
        appearance: WinAppearance::System,
        size: (1380, 860),
        limits: Limits::standalone(),
        login_item: false,
        ..AppOptions::default()
    };
    run_app(AppSource::Rust(root), options)
}

#[cfg(target_os = "macos")]
fn launch(config: LaunchConfig) -> std::process::ExitCode {
    use nsh_platform_macos::{AppOptions, AppSource, Appearance as MacAppearance, Limits, run_app};

    let root = build_root(config);
    let options = AppOptions {
        app_id: "dev.rtstudio.app".into(),
        title: "rtstudio".into(),
        appearance: MacAppearance::System,
        size: (1380, 860),
        limits: Limits::standalone(),
        login_item: false,
        ..AppOptions::default()
    };
    run_app(AppSource::Rust(root), options)
}

#[cfg(target_os = "linux")]
fn launch(config: LaunchConfig) -> std::process::ExitCode {
    use nsh_platform_linux::{
        AppOptions, AppSource, Appearance as LinuxAppearance, Limits, run_app,
    };

    let root = build_root(config);
    let options = AppOptions {
        app_id: "dev.rtstudio.app".into(),
        title: "rtstudio".into(),
        appearance: LinuxAppearance::System,
        size: (1380, 860),
        limits: Limits::standalone(),
        login_item: false,
        ..AppOptions::default()
    };
    run_app(AppSource::Rust(root), options)
}

fn main() -> std::process::ExitCode {
    install();
    let raw: Vec<_> = std::env::args().skip(1).collect();
    let opts = rtstudio_ui::terminal::parse("rtstudio", &raw);
    if cli::is_gui(&opts) {
        return launch(parse_launch_config(&opts.args));
    }
    cli::run(&opts)
}
