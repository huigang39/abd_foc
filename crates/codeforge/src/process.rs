use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub fn run(
    executable: &Path,
    args: &[String],
    cwd: &Path,
    timeout: Duration,
) -> Result<String, String> {
    run_with_env(executable, args, cwd, timeout, &[])
}
pub fn run_with_env(
    executable: &Path,
    args: &[String],
    cwd: &Path,
    timeout: Duration,
    environment: &[(String, String)],
) -> Result<String, String> {
    let mut command = Command::new(executable);
    command
        .args(args)
        .envs(environment.iter().map(|(k, v)| (k, v)))
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("{}: {e}", executable.display()))?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let collect = |mut stream: Box<dyn Read + Send>| {
        let mut result = Vec::new();
        let mut chunk = [0u8; 8192];
        while let Ok(count) = stream.read(&mut chunk) {
            if count == 0 {
                break;
            }
            result.extend_from_slice(&chunk[..count]);
            if result.len() > 4 * 1024 * 1024 {
                result.drain(..result.len() - 4 * 1024 * 1024);
            }
        }
        String::from_utf8_lossy(&result).into_owned()
    };
    let out = thread::spawn(move || collect(Box::new(stdout)));
    let err = thread::spawn(move || collect(Box::new(stderr)));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if started.elapsed() < timeout => thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err("外部工具执行超时。".to_string());
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(error.to_string());
            }
        }
    };
    let output = format!(
        "{}{}",
        out.join().unwrap_or_default(),
        err.join().unwrap_or_default()
    );
    if status?.success() {
        Ok(output)
    } else {
        Err(format!("{} 执行失败：\n{output}", executable.display()))
    }
}
