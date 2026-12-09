use std::{
    io::Read,
    path::Path,
    process::{Command, ExitStatus, Stdio},
    sync::mpsc::{self, Sender},
    thread,
    time::{Duration, Instant},
};

pub(super) fn run(
    executable: &Path,
    args: &[String],
    progress: &mut dyn FnMut(&str),
) -> Result<(ExitStatus, String), String> {
    let mut command = Command::new(executable);
    command
        .args(args)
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
        .map_err(|e| crate::diagnostics::io_error("启动 J-Link", executable, &e))?;
    let (tx, rx) = mpsc::channel();
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let out = thread::spawn(move || collect(stdout, Some(tx)));
    let err = thread::spawn(move || collect(stderr, None));
    let started = Instant::now();
    let result = loop {
        for line in rx.try_iter() {
            progress(&line);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if started.elapsed() < Duration::from_secs(90) => {
                thread::sleep(Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break Err("烧录工具长时间没有完成。请检查探针和设备供电后重试。".to_owned());
            }
        }
    };
    let output = out
        .join()
        .unwrap_or_else(|_| Err("读取 J-Link 输出失败。".into()));
    let errors = err
        .join()
        .unwrap_or_else(|_| Err("读取 J-Link 错误输出失败。".into()));
    for line in rx.try_iter() {
        progress(&line);
    }
    let text = format!("{}\n{}", output?, errors?);
    result.map(|status| (status, text))
}

fn collect(mut pipe: impl Read, progress: Option<Sender<String>>) -> Result<String, String> {
    let mut bytes = Vec::new();
    let mut line = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let count = match pipe.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("读取 J-Link 输出失败：{error}")),
        };
        bytes.extend_from_slice(&buffer[..count]);
        let Some(progress) = &progress else {
            continue;
        };
        for &byte in &buffer[..count] {
            match byte {
                b'\r' | b'\n' => {
                    if !line.is_empty() {
                        let _ = progress.send(String::from_utf8_lossy(&line).into_owned());
                        line.clear();
                    }
                }
                8 => {
                    line.pop();
                }
                _ => {
                    line.push(byte);
                    if byte == b'%' {
                        let _ = progress.send(String::from_utf8_lossy(&line).into_owned());
                    }
                    if line.len() >= 16384 {
                        line.clear();
                    }
                }
            }
        }
    }
    if let Some(progress) = progress
        && !line.is_empty()
    {
        let _ = progress.send(String::from_utf8_lossy(&line).into_owned());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
