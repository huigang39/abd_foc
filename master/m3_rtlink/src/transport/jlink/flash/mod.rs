mod diagnostics {
    use std::path::Path;

    pub(super) fn failure(text: &str, log: &Path) -> String {
        let lower = text.to_ascii_lowercase();
        let writing = lower
            .lines()
            .any(|line| line.trim_start().starts_with("j-link>loadfile"));
        let (summary, action) = if !writing
            && lower.contains("updating firmware")
            && (lower.contains("communication timed out")
                || lower.contains("could not read j-link capabilities")
                || lower.contains("cannot connect to the probe"))
        {
            (
                "J-Link 调试器固件升级中断, 尚未开始烧录",
                "请拔插 J-Link USB 后重试, 升级期间不要断开; 若反复升级, 请关闭使用旧版 J-Link 驱动的 Ozone, Embedded Studio 等软件",
            )
        } else if !writing
            && (lower.contains("failed to initialized dap")
                || lower.contains("cannot connect to target")
                || lower.contains("cannot connect to cpu")
                || lower.contains("could not find core in jtag chain")
                || lower.contains("no idcode detected")
                || lower.contains("failed to identify target")
                || lower.contains("totalirlen = ?,"))
        {
            (
                "无法连接芯片, 尚未开始烧录",
                "请检查调试接口(SWD / JTAG), GND, NRST 接线与目标供电, 并关闭占用调试器的软件",
            )
        } else if !writing && (lower.contains("unknown device") || lower.contains("\ndevice>")) {
            (
                "J-Link 未识别所选芯片型号, 尚未开始烧录",
                "请核对 J-Link 目标芯片型号, 或升级 SEGGER J-Link 驱动软件包",
            )
        } else if !writing
            && (lower.contains("cannot connect to j-link")
                || lower.contains("cannot connect to the probe")
                || lower.contains("could not read j-link capabilities")
                || lower.contains("no emulators connected"))
        {
            (
                "无法连接 J-Link",
                "请检查 USB 连接, 重新插拔调试器后刷新并选择",
            )
        } else if lower.contains("verify failed") || lower.contains("verification failed") {
            (
                "固件写入后校验失败",
                "请降低调试时钟频率, 并检查固件地址与芯片型号",
            )
        } else if writing {
            (
                "烧录未完成",
                "请检查芯片型号, 固件地址与 Flash 保护状态, 并查看详细日志",
            )
        } else {
            ("J-Link 操作未完成", "请展开详情查看具体原因")
        };
        crate::transport::diagnostics::message(
            summary,
            action,
            format!("日志: {}\n{text}", log.display()),
        )
    }
}
mod process {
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
            .map_err(|e| crate::transport::diagnostics::io_error("启动 J-Link", executable, &e))?;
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
                    break Err("烧录工具长时间没有完成. 请检查调试器和设备供电后重试".to_owned());
                }
            }
        };
        let output = out
            .join()
            .unwrap_or_else(|_| Err("读取 J-Link 输出失败".into()));
        let errors = err
            .join()
            .unwrap_or_else(|_| Err("读取 J-Link 错误输出失败".into()));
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
                Err(error) => return Err(format!("读取 J-Link 输出失败: {error}")),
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
}
mod progress {
    pub(super) struct FlashProgress {
        segments: Vec<usize>,
        verified: usize,
        verifying: bool,
        downloading: bool,
        erase_total: usize,
        erase_done: usize,
        erasing_extra: bool,
        last: String,
    }

    impl FlashProgress {
        pub(super) fn new(segments: Vec<usize>, erase_total: usize) -> Self {
            Self {
                segments,
                verified: 0,
                verifying: false,
                downloading: false,
                erase_total,
                erase_done: 0,
                erasing_extra: false,
                last: String::new(),
            }
        }

        pub(super) fn feed(&mut self, line: &str, report: &dyn Fn(&str)) {
            let line = line.trim();
            let lower = line.to_ascii_lowercase();
            let message = if lower.starts_with("j-link>loadfile ") {
                self.downloading = true;
                Some("[下载] 写入与校验固件".to_owned())
            } else if !self.downloading {
                None
            } else if lower.starts_with("j-link>verifybin ") {
                self.verifying = true;
                Some(self.verification())
            } else if lower == "verify successful." && self.verifying {
                self.verifying = false;
                self.verified = (self.verified + 1).min(self.segments.len());
                Some(self.verification())
            } else if lower.starts_with("j-link>erase")
                && self.verified == self.segments.len()
                && self.erase_total > 0
            {
                if self.erasing_extra {
                    self.erase_done = (self.erase_done + 1).min(self.erase_total);
                }
                self.erasing_extra = true;
                Some(self.cleanup())
            } else if self.erasing_extra {
                if lower == "erasing done." || lower.ends_with("deleted.") {
                    self.erase_done = (self.erase_done + 1).min(self.erase_total);
                    self.erasing_extra = false;
                    Some(self.cleanup())
                } else if lower == "j-link>r" {
                    self.erasing_extra = false;
                    Some("[复位 0/1] 复位设备".to_owned())
                } else if lower == "j-link>g" {
                    self.erasing_extra = false;
                    Some("[复位 1/1] 启动设备".to_owned())
                } else {
                    None
                }
            } else if lower == "j-link>r" && self.verified == self.segments.len() {
                Some("[复位 0/1] 复位设备".to_owned())
            } else if lower == "j-link>g" && self.verified == self.segments.len() {
                Some("[复位 1/1] 启动设备".to_owned())
            } else {
                [
                    ("comparing flash", "比较", "比较固件"),
                    ("erasing flash", "擦除", "擦除 Flash"),
                    ("programming flash", "写入", "写入固件"),
                    ("verifying flash", "校验", "校验 Flash"),
                ]
                .into_iter()
                .find_map(|(prefix, stage, label)| {
                    if !lower.starts_with(prefix) {
                        return None;
                    }
                    let end = lower.rfind('%')?;
                    let digits = lower[..end].rsplit(|c: char| !c.is_ascii_digit()).next()?;
                    let percent = digits.parse::<u8>().ok().filter(|value| *value <= 100)?;
                    Some(format!("[{stage} {percent}/100] {label}"))
                })
            };
            if let Some(message) = message
                && self.last != message
            {
                report(&message);
                self.last = message;
            }
        }

        fn verification(&self) -> String {
            let done: usize = self.segments[..self.verified].iter().sum();
            let total: usize = self.segments.iter().sum();
            format!(
                "[读回校验 {done}/{total}] 读回校验 ({}/{} 段)",
                self.verified,
                self.segments.len()
            )
        }

        fn cleanup(&self) -> String {
            format!(
                "[清理 {}/{}] 清理所选分区 ({}/{})",
                self.erase_done, self.erase_total, self.erase_done, self.erase_total
            )
        }
    }

    pub(super) struct EraseProgress {
        erasing: bool,
        done: bool,
        last: String,
    }

    impl EraseProgress {
        pub(super) fn new() -> Self {
            Self {
                erasing: false,
                done: false,
                last: String::new(),
            }
        }

        pub(super) fn feed(&mut self, line: &str, report: &dyn Fn(&str)) {
            let line = line.trim();
            let lower = line.to_ascii_lowercase();
            let message = if lower.starts_with("j-link>connect") {
                Some("[连接] 连接目标芯片".to_owned())
            } else if lower.starts_with("j-link>erase") {
                self.erasing = true;
                Some("[擦除 0/100] 擦除 Flash".to_owned())
            } else if !self.erasing {
                None
            } else if lower == "erasing done." || lower.ends_with("deleted.") {
                self.done = true;
                Some("[擦除 100/100] Flash 擦除完成".to_owned())
            } else if lower == "j-link>r" && self.done {
                Some("[复位 0/1] 复位设备".to_owned())
            } else if lower == "j-link>g" && self.done {
                Some("[复位 1/1] 启动设备".to_owned())
            } else {
                [
                    ("comparing flash", "比较", "检查待擦除扇区"),
                    ("erasing flash", "擦除", "擦除 Flash"),
                ]
                .into_iter()
                .find_map(|(prefix, stage, label)| {
                    if !lower.starts_with(prefix) {
                        return None;
                    }
                    let end = lower.rfind('%')?;
                    let digits = lower[..end].rsplit(|c: char| !c.is_ascii_digit()).next()?;
                    let percent = digits.parse::<u8>().ok().filter(|value| *value <= 100)?;
                    Some(format!("[{stage} {percent}/100] {label}"))
                })
            };
            if let Some(message) = message
                && self.last != message
            {
                report(&message);
                self.last = message;
            }
        }
    }
}
mod image;
mod runner;
pub use image::{FirmwareImage, Segment, read as read_image};
pub use runner::{
    FlashOptions, erase_with_progress, flash_checked_with_progress, flash_with_options,
    flash_with_progress, jlink_executable,
};
