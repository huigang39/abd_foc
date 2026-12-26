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
    let exe = crate::compiler::text(executable);
    let workdir = crate::compiler::text(cwd);
    let mut command = Command::new(&exe);
    command
        .args(args)
        .envs(environment.iter().map(|(k, v)| (k, v)))
        .current_dir(&workdir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    rt_shared::fs_util::hide_console_window(&mut command);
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
        decode_output(&result)
    };
    let out = thread::spawn(move || collect(Box::new(stdout)));
    let err = thread::spawn(move || collect(Box::new(stderr)));
    let started = Instant::now();
    let mut poll_ms = 1u64;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if started.elapsed() < timeout => {
                thread::sleep(Duration::from_millis(poll_ms));
                poll_ms = (poll_ms * 2).min(10);
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err("外部工具执行超时".to_string());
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
        Err(format!("{} 执行失败:\n{output}", executable.display()))
    }
}

pub fn decode_output(bytes: &[u8]) -> String {
    #[cfg(windows)]
    {
        decode_windows_output(bytes, 0)
    }
    #[cfg(not(windows))]
    {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[cfg(windows)]
fn decode_windows_output(bytes: &[u8], code_page: u32) -> String {
    bytes
        .split_inclusive(|byte| *byte == b'\n')
        .map(|line| {
            if let Ok(text) = std::str::from_utf8(line) {
                return text.to_owned();
            }
            decode_code_page(line, code_page)
                .unwrap_or_else(|| String::from_utf8_lossy(line).into_owned())
        })
        .collect()
}

#[cfg(windows)]
fn decode_code_page(bytes: &[u8], code_page: u32) -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            flags: u32,
            input: *const u8,
            input_length: i32,
            output: *mut u16,
            output_length: i32,
        ) -> i32;
    }
    let length = i32::try_from(bytes.len()).ok()?;
    let count = unsafe {
        MultiByteToWideChar(
            code_page,
            8,
            bytes.as_ptr(),
            length,
            std::ptr::null_mut(),
            0,
        )
    };
    if count <= 0 {
        return None;
    }
    let mut wide = vec![0; count as usize];
    let written = unsafe {
        MultiByteToWideChar(
            code_page,
            8,
            bytes.as_ptr(),
            length,
            wide.as_mut_ptr(),
            count,
        )
    };
    (written == count).then(|| String::from_utf16_lossy(&wide))
}
