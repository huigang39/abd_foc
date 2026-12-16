use super::{BufRead, BufReader, Command, Path, PathBuf, StartupStage, Stdio, ToolPathsConfig};
use tempfile::TempDir;

fn managed_tools(config: &ToolPathsConfig) -> impl Iterator<Item = &'static str> {
    [
        ("rtcode", &config.rtcode),
        ("rtlink", &config.rtlink),
        ("rtscope", &config.rtscope),
    ]
    .into_iter()
    .filter_map(|(name, configured)| {
        configured
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
            .then_some(name)
    })
}

fn build_command(exe: &Path, config: &ToolPathsConfig) -> Option<(Command, PathBuf)> {
    let output = exe.parent()?;
    let profile = output.file_name()?.to_str()?;
    let target = output.parent()?;
    let root = target.parent()?;
    if !matches!(profile, "debug" | "release")
        || target.file_name()? != "target"
        || !root.join("Cargo.lock").is_file()
        || !root.join("Cargo.toml").is_file()
        || !root.join("tools/rtstudio/Cargo.toml").is_file()
    {
        return None;
    }
    let mut packages = managed_tools(config).peekable();
    packages.peek()?;
    let cargo = std::env::var_os("CARGO")
        .map(PathBuf::from)
        .unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    let artifacts = if cfg!(windows) {
        if std::env::var_os("CARGO_BUILD_BUILD_DIR").is_none() {
            command.env("CARGO_BUILD_BUILD_DIR", target);
        }
        target.join("rtstudio-tools")
    } else {
        target.to_path_buf()
    };
    command
        .current_dir(root)
        .args([
            "build",
            "--locked",
            "--bins",
            "--color",
            "never",
            "--target-dir",
        ])
        .arg(&artifacts)
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    if profile == "release" {
        command.arg("--release");
    }
    for package in packages {
        command.args(["-p", package]);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    Some((command, artifacts.join(profile)))
}

fn stage_tools(output: &Path, config: &ToolPathsConfig) -> Result<TempDir, String> {
    let runtime = tempfile::Builder::new()
        .prefix("session-")
        .tempdir_in(output)
        .map_err(|e| format!("无法创建配套工具运行目录，{e}"))?;
    for name in managed_tools(config) {
        let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        std::fs::copy(output.join(&file), runtime.path().join(&file))
            .map_err(|e| format!("无法准备配套工具 {file}，{e}"))?;
    }
    Ok(runtime)
}

fn cargo_progress(line: &str) -> Option<StartupStage> {
    match line.split_whitespace().next()? {
        "Compiling" => Some(StartupStage::BuildingTools),
        "Blocking" => Some(StartupStage::WaitingForCargo),
        _ => None,
    }
}

pub(super) fn prepare(
    config: &ToolPathsConfig,
    progress: impl Fn(StartupStage),
) -> Result<Option<TempDir>, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let Some((mut cmd, output_dir)) = build_command(&exe, config) else {
        return Ok(None);
    };
    let mut child = cmd
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("无法启动 Cargo 检查配套工具，{e}"))?;
    let mut output = Vec::new();
    if let Some(stderr) = child.stderr.take() {
        let mut reader = BufReader::new(stderr);
        loop {
            let start = output.len();
            match reader.read_until(b'\n', &mut output) {
                Ok(0) => break,
                Ok(_) => {
                    if let Some(stage) = cargo_progress(&String::from_utf8_lossy(&output[start..]))
                    {
                        progress(stage);
                    }
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("读取工具构建输出失败，{e}"));
                }
            }
        }
    }
    let status = child.wait().map_err(|e| format!("等待工具构建失败，{e}"))?;
    if !status.success() {
        let detail = String::from_utf8_lossy(&output);
        return Err(format!("工作区工具构建失败（{status}）\n{}", detail.trim()));
    }
    if cfg!(windows) {
        return stage_tools(&output_dir, config).map(Some);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn workspace() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("tools/rtstudio")).unwrap();
        for file in ["Cargo.lock", "Cargo.toml", "tools/rtstudio/Cargo.toml"] {
            fs::write(root.join(file), "").unwrap();
        }
        dir
    }

    #[test]
    fn progress_distinguishes_builds_from_locks_and_up_to_date_tools() {
        assert_eq!(
            cargo_progress("    Blocking waiting for file lock"),
            Some(StartupStage::WaitingForCargo)
        );
        assert_eq!(
            cargo_progress("   Compiling rtcode v0.2.0"),
            Some(StartupStage::BuildingTools)
        );
        assert_eq!(cargo_progress("    Finished dev profile"), None);
        assert_eq!(cargo_progress("error: Compiling failed"), None);
    }

    #[test]
    fn existing_siblings_are_checked_even_after_a_studio_only_build() {
        let dir = workspace();
        let root = dir.path();
        for profile in ["debug", "release"] {
            let output = root.join("target").join(profile);
            fs::create_dir_all(&output).unwrap();
            fs::write(
                output.join(format!("rtcode{}", std::env::consts::EXE_SUFFIX)),
                "stale",
            )
            .unwrap();
            let config = ToolPathsConfig {
                rtlink: Some("custom".into()),
                ..Default::default()
            };
            let (cmd, artifacts) = build_command(&output.join("rtstudio"), &config).unwrap();
            if cfg!(windows) {
                assert_eq!(artifacts, root.join("target/rtstudio-tools").join(profile));
            } else {
                assert_eq!(artifacts, output);
            }
            assert_eq!(cmd.get_current_dir(), Some(root));
            let args: Vec<_> = cmd.get_args().collect();
            assert_eq!(args.iter().any(|s| *s == "--release"), profile == "release");
            assert!(args.iter().any(|s| *s == "rtcode"));
            assert!(args.iter().any(|s| *s == "rtscope"));
            assert!(!args.iter().any(|s| *s == "rtlink"));
        }
    }

    #[test]
    fn tool_sessions_leave_build_outputs_replaceable_and_custom_paths_untouched() {
        use super::super::discovery::resolve_binary;

        let dir = tempfile::tempdir().unwrap();
        let output = dir.path();
        let custom = output.join("custom");
        fs::write(&custom, "custom").unwrap();
        let config = ToolPathsConfig {
            rtlink: Some(custom.to_str().unwrap().to_owned()),
            rtscope: Some("  ".into()),
            ..Default::default()
        };
        let code = output.join(format!("rtcode{}", std::env::consts::EXE_SUFFIX));
        let scope = output.join(format!("rtscope{}", std::env::consts::EXE_SUFFIX));
        fs::write(&code, "first").unwrap();
        fs::write(&scope, "scope").unwrap();
        let first = stage_tools(output, &config).unwrap();
        let first_dir = first.path().to_path_buf();
        let resolve = |tool, path| resolve_binary(tool, path, Some(&first_dir)).unwrap();
        assert_eq!(resolve("rtlink", config.rtlink.as_deref()), custom);
        assert_eq!(
            fs::read(resolve("rtscope", config.rtscope.as_deref())).unwrap(),
            b"scope"
        );
        let running = resolve("rtcode", None);
        #[cfg(windows)]
        let lock = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::File::options()
                .read(true)
                .share_mode(1)
                .open(&running)
                .unwrap()
        };
        fs::write(&code, "second").unwrap();
        let second = stage_tools(output, &config).unwrap();
        assert_eq!(fs::read(&running).unwrap(), b"first");
        assert_eq!(
            fs::read(second.path().join(code.file_name().unwrap())).unwrap(),
            b"second"
        );
        #[cfg(windows)]
        drop(lock);
        drop(first);
        assert!(!first_dir.exists());
        assert!(second.path().exists());
    }

    #[test]
    fn missing_build_output_does_not_start_stale_tools() {
        let dir = tempfile::tempdir().unwrap();
        let error = stage_tools(dir.path(), &ToolPathsConfig::default()).unwrap_err();
        assert!(error.contains("rtcode"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn portable_and_fully_configured_installations_do_not_invoke_cargo() {
        let dir = workspace();
        let root = dir.path();
        let config = ToolPathsConfig::default();
        assert!(build_command(&root.join("dist/rtstudio"), &config).is_none());
        assert!(build_command(&root.join("copy/target/debug/rtstudio"), &config).is_none());
        let config = ToolPathsConfig {
            rtcode: Some("a".into()),
            rtlink: Some("b".into()),
            rtscope: Some("c".into()),
        };
        assert!(build_command(&root.join("target/debug/rtstudio"), &config).is_none());
    }
}
