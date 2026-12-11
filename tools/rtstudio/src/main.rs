#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use nsh_core::{
    desktop::MainWindowOptions,
    element::Root,
    geometry::{Size, px},
    platform::Appearance,
};
use rtstudio::shell::{LaunchConfig, StudioApp, StudioAppProps, set_launch_config};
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

fn parse_launch_config() -> LaunchConfig {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let initial_mode = if args.iter().any(|a| a == "--operate" || a == "--preview-scope") {
        Some("operate".into())
    } else if args.iter().any(|a| a == "--simulate") {
        Some("simulate".into())
    } else {
        find_option(&args, "--mode")
    };
    let project_path = find_option(&args, "--project").map(PathBuf::from);
    let profile_path = find_option(&args, "--profile").map(PathBuf::from);
    let smoke_seconds = find_option(&args, "--smoke-seconds").and_then(|s| s.parse::<f64>().ok());

    LaunchConfig {
        initial_mode,
        project_path,
        profile_path,
        smoke_seconds,
        orchestrator: None,
    }
}

fn build_root(config: LaunchConfig) -> Root {
    set_launch_config(config);
    let mut mw = MainWindowOptions::default();
    mw.default_size = Some(Size::new(px(1360.0), px(860.0)));
    Root::new::<StudioApp>(StudioAppProps::default)
        .app_id("dev.rtstudio.app")
        .appearance(Appearance::Light)
        .main_window(mw)
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use nsh_platform_windows::{
        AppOptions, AppSource, Appearance as WinAppearance, Limits, run_app,
    };

    let config = parse_launch_config();
    let root = build_root(config);
    let options = AppOptions {
        app_id: "dev.rtstudio.app".into(),
        title: "rtstudio".into(),
        appearance: WinAppearance::Light,
        size: (1360, 860),
        limits: Limits::standalone(),
        login_item: false,
        ..AppOptions::default()
    };
    run_app(AppSource::Rust(root), options)
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    let config = parse_launch_config();
    let root = build_root(config);
    nsh_platform_macos::run_rust_app(root, "rtstudio")
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    let config = parse_launch_config();
    let root = build_root(config);
    nsh_platform_linux::run_rust_app(root, "rtstudio")
}
