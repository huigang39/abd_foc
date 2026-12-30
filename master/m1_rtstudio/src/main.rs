#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod connection;
mod diagnostics;
mod panels;
mod registration;
mod releases;
pub(crate) mod ui;

#[cfg(test)]
#[path = "../../../test/t1_master/project_profiles.rs"]
mod project_profiles;
#[cfg(test)]
mod stress_tests;
#[cfg(test)]
mod tests;
use crate::ui::shell::{LaunchConfig, StudioApp, StudioAppProps, set_launch_config};
use nsh_core::{
    desktop::{MainWindowOptions, TitleBarOptions, TitleBarStyle},
    element::Root,
    geometry::{Size, px},
    platform::Appearance,
};
use registration::install;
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
                .find(|a| {
                    !a.starts_with('-')
                        && rt_shared::project::is_workbench_file(std::path::Path::new(a))
                })
                .map(PathBuf::from)
        });
    let project_path = find_option(args, "--project")
        .filter(|s| !rt_shared::project::is_workbench_file(std::path::Path::new(s)))
        .or_else(|| {
            args.first()
                .filter(|s| rt_shared::project::is_project_file(std::path::Path::new(s)))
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
    mw.restore_bounds = true;
    mw.attributes.title_bar = Some(tb);
    mw.attributes.min_size = Some(Some(Size::new(px(1020.0), px(660.0))));

    let initial_appearance = crate::ui::cli_client::StudioPreferences::load()
        .appearance
        .resolve_now();
    let mut root = Root::new::<StudioApp>(StudioAppProps::default)
        .app_id("dev.rtstudio.app")
        .appearance(initial_appearance)
        .main_window(mw);
    root = root.font(include_bytes!("../assets/fonts/MiSans-Medium.woff2").as_slice());
    root = root.font(include_bytes!("../assets/fonts/MiSans-Semibold.woff2").as_slice());
    root = root.font(include_bytes!("../assets/fonts/MiSans-Bold.woff2").as_slice());
    root = root.font(include_bytes!("../assets/fonts/Digital-7-Mono.ttf").as_slice());
    if let Ok(toks) = nsh_base::tokens_of(Some(crate::ui::theme::GALLERY_THEME_JSON)) {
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
    let initial = match crate::ui::cli_client::StudioPreferences::load()
        .appearance
        .resolve_now()
    {
        Appearance::Light => WinAppearance::Light,
        Appearance::Dark => WinAppearance::Dark,
        Appearance::System => WinAppearance::System,
    };
    let options = AppOptions {
        app_id: "dev.rtstudio.app".into(),
        title: "ABD-FOC".into(),
        appearance: initial,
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
    let initial = match crate::ui::cli_client::StudioPreferences::load()
        .appearance
        .resolve_now()
    {
        Appearance::Light => MacAppearance::Light,
        Appearance::Dark => MacAppearance::Dark,
        Appearance::System => MacAppearance::System,
    };
    let options = AppOptions {
        app_id: "dev.rtstudio.app".into(),
        title: "ABD-FOC".into(),
        appearance: initial,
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
    let initial = match crate::ui::cli_client::StudioPreferences::load()
        .appearance
        .resolve_now()
    {
        Appearance::Light => LinuxAppearance::Light,
        Appearance::Dark => LinuxAppearance::Dark,
        Appearance::System => LinuxAppearance::System,
    };
    let options = AppOptions {
        app_id: "dev.rtstudio.app".into(),
        title: "ABD-FOC".into(),
        appearance: initial,
        size: (1380, 860),
        limits: Limits::standalone(),
        login_item: false,
        ..AppOptions::default()
    };
    run_app(AppSource::Rust(root), options).into()
}

fn main() -> std::process::ExitCode {
    let raw: Vec<_> = std::env::args().skip(1).collect();
    if raw.first().is_some_and(|s| s == "update") {
        return update_command(&raw[1..]);
    }
    let opts = crate::ui::terminal::parse("rtstudio", &raw);
    if let Some(code) = rt_shared::updates::route("rtstudio", cli::is_gui(&opts)) {
        return code;
    }
    install();
    if cli::is_gui(&opts) {
        if opts.lang.is_none() {
            crate::ui::terminal::set_lang(crate::ui::terminal::Lang::Zh);
        }
        return launch(parse_launch_config(&opts.args));
    }
    cli::run(&opts)
}

fn update_command(args: &[String]) -> std::process::ExitCode {
    let result = (|| -> Result<_, String> {
        let store = rt_shared::updates::Store::installed().ok_or("当前目录未配置签名更新")?;
        let v: Vec<_> = args
            .iter()
            .map(String::as_str)
            .filter(|a| *a != "--json")
            .collect();
        match v.as_slice(){
            [] | ["status"]=>{},
            ["pause"]=>store.pause(true)?,
            ["resume"]=>store.pause(false)?,
            ["rollback"]=>store.rollback()?,
            ["cancel"]=>store.cancel()?,
            ["check"]=>store.check(false)?,
            ["stage",tag]=>{store.stage_tag(tag)?;},
            ["import",file]=>{store.import(std::path::Path::new(file))?;},
            _=>return Err("update status | check | pause | resume | rollback | cancel | stage <版本> | import <清单>".into())
        }
        store.status()
    })();
    match result {
        Ok(s) => {
            println!("{}", serde_json::json!(s));
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            println!("{}", serde_json::json!({"error":e}));
            std::process::ExitCode::FAILURE
        }
    }
}
