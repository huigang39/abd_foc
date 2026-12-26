use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug)]
pub struct FlashOptions {
    pub probe: Option<u32>,
    pub speed_khz: u32,
    pub device: String,
    pub transport: Option<crate::transport::DebugInterface>,
    pub address: Option<u32>,
    pub protected_regions: Vec<std::ops::Range<u32>>,
    pub erase_regions: Vec<std::ops::Range<u32>>,
}
impl Default for FlashOptions {
    fn default() -> Self {
        Self {
            probe: None,
            speed_khz: 4000,
            device: String::new(),
            transport: None,
            address: None,
            protected_regions: Vec::new(),
            erase_regions: Vec::new(),
        }
    }
}
impl FlashOptions {
    pub fn interface(&self) -> &'static str {
        self.transport
            .unwrap_or(crate::transport::DebugInterface::Swd)
            .name()
    }
    pub fn is_jtag(&self) -> bool {
        matches!(self.transport, Some(crate::transport::DebugInterface::Jtag))
    }
    pub(crate) fn jtag_script_prefix(&self) -> &'static str {
        if self.is_jtag() {
            "jtagconf -1,-1\n"
        } else {
            ""
        }
    }
    pub(crate) fn command_args(&self, script: &Path) -> Vec<String> {
        let mut args = vec![
            "-device".into(),
            self.device.clone(),
            "-if".into(),
            self.interface().to_owned(),
        ];
        if self.is_jtag() {
            args.push("-jtagconf".into());
            args.push("-1,-1".into());
        }
        args.extend([
            "-speed".into(),
            self.speed_khz.to_string(),
            "-autoconnect".into(),
            "1".into(),
            "-NoGui".into(),
            "1".into(),
            "-ExitOnError".into(),
            "1".into(),
            "-SelectEmuBySN".into(),
            self.probe.unwrap_or_default().to_string(),
            "-CommandFile".into(),
            script.to_string_lossy().into_owned(),
        ]);
        args
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.device.trim().is_empty() {
            return Err("请先选择目标芯片".into());
        }
        if self.interface() == "未选择" {
            return Err("当前芯片未声明调试接口, 请选择 SWD 或 JTAG".into());
        }
        if self.probe.is_none_or(|serial| serial == 0) {
            return Err("请选择 J-Link 调试器".into());
        }
        if !(5..=50000).contains(&self.speed_khz) {
            return Err("调试速度须为 5~50000 kHz".into());
        }
        if self.device.is_empty()
            || self.device.len() > 128
            || !self
                .device
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-./".contains(c))
        {
            return Err("请填写有效的 J-Link 芯片型号".into());
        }
        Ok(())
    }
}

pub use crate::transport::jlink::jlink_executable;

fn prepare(
    image: &super::image::FirmwareImage,
    options: &FlashOptions,
    directory: &Path,
) -> Result<PathBuf, String> {
    protect_online_parameters(image, options)?;
    validate_erase_regions(image, options)?;
    std::fs::create_dir_all(directory)
        .map_err(|e| crate::transport::diagnostics::io_error("创建烧录记录", directory, &e))?;
    if directory.to_string_lossy().contains(['"', '\n', '\r']) {
        return Err("烧录记录路径含有特殊字符, 请修改临时目录后重试".into());
    }
    let firmware = directory.join(if image.binary {
        "firmware.bin"
    } else {
        "firmware.hex"
    });
    std::fs::write(&firmware, &image.bytes)
        .map_err(|e| crate::transport::diagnostics::io_error("准备固件副本", &firmware, &e))?;
    let address = if image.binary {
        format!(", 0x{:08X}", image.segments[0].address)
    } else {
        String::new()
    };
    let mut commands = format!(
        "exitonerror 1\nsi {}\n{}speed {}\nconnect\nr\nh\nloadfile \"{}\"{}\n",
        options.interface(),
        options.jtag_script_prefix(),
        options.speed_khz,
        firmware.display(),
        address
    );
    for (index, segment) in image.segments.iter().enumerate() {
        let binary = directory.join(format!("verify-{index}.bin"));
        std::fs::write(&binary, &segment.bytes)
            .map_err(|e| crate::transport::diagnostics::io_error("准备校验数据", &binary, &e))?;
        commands.push_str(&format!(
            "verifybin \"{}\", 0x{:08X}\n",
            binary.display(),
            segment.address
        ));
    }
    if !options.erase_regions.is_empty() {
        commands.push_str("exec EnableEraseAllFlashBanks\n");
    }
    for region in &options.erase_regions {
        commands.push_str(&format!(
            "erase 0x{:08X}, 0x{:08X}\n",
            region.start,
            region.end - 1
        ));
    }
    commands.push_str("r\ng\nqc\n");
    let script = directory.join("flash.jlink");
    std::fs::write(&script, commands)
        .map_err(|e| crate::transport::diagnostics::io_error("保存烧录脚本", &script, &e))?;
    Ok(script)
}

fn validate_erase_regions(
    image: &super::image::FirmwareImage,
    options: &FlashOptions,
) -> Result<(), String> {
    for region in &options.erase_regions {
        if region.end <= region.start {
            return Err("待清空的存储分区范围无效".into());
        }
        for segment in &image.segments {
            let start = u64::from(segment.address);
            let end = start + segment.bytes.len() as u64;
            if start < u64::from(region.end) && end > u64::from(region.start) {
                return Err(format!(
                    "待清空分区 (0x{:08X}~0x{:08X}) 与固件镜像重叠, 不能烧录",
                    region.start,
                    region.end - 1
                ));
            }
        }
        for protected in &options.protected_regions {
            if protected == region {
                continue;
            }
            if u64::from(region.start) < u64::from(protected.end)
                && u64::from(region.end) > u64::from(protected.start)
            {
                return Err(format!(
                    "待清空分区 (0x{:08X}~0x{:08X}) 与受保护区间 (0x{:08X}~0x{:08X}) 重叠, 不能烧录",
                    region.start,
                    region.end - 1,
                    protected.start,
                    protected.end - 1
                ));
            }
        }
    }
    Ok(())
}

fn protect_online_parameters(
    image: &super::image::FirmwareImage,
    options: &FlashOptions,
) -> Result<(), String> {
    for region in &options.protected_regions {
        for segment in &image.segments {
            let start = u64::from(segment.address);
            let end = start + segment.bytes.len() as u64;
            if start < u64::from(region.end) && end > u64::from(region.start) {
                return Err(format!(
                    "固件占用了配置中的存储扇区 (0x{:08X}~0x{:08X}), 不能烧录",
                    region.start,
                    region.end - 1
                ));
            }
        }
    }
    Ok(())
}

pub fn flash_with_options(file: &Path, options: FlashOptions) -> Result<PathBuf, String> {
    flash_with_progress(file, options, &|_| {})
}

pub fn flash_with_progress(
    file: &Path,
    options: FlashOptions,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<PathBuf, String> {
    flash_checked_with_progress(file, options, None, progress)
}

pub fn flash_checked_with_progress(
    file: &Path,
    options: FlashOptions,
    expected_sha256: Option<&str>,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<PathBuf, String> {
    flash_checked_with_event(file, options, expected_sha256, &|ev| {
        progress(&ev.format_cli())
    })
}

pub fn flash_checked_with_event(
    file: &Path,
    options: FlashOptions,
    expected_sha256: Option<&str>,
    progress: &(dyn Fn(&super::FlashProgressEvent) + Send + Sync),
) -> Result<PathBuf, String> {
    use super::{FlashProgressEvent, FlashProgressStage};
    use sha2::{Digest, Sha256};
    progress(&FlashProgressEvent::new(
        FlashProgressStage::Prepare,
        None,
        "检查固件与烧录配置",
    ));
    options.validate()?;
    let image = super::image::read(file, options.address)?;
    if let Some(expected) = expected_sha256
        && !expected.eq_ignore_ascii_case(&format!("{:x}", Sha256::digest(&image.bytes)))
    {
        return Err("固件与构建清单的 SHA-256 不一致, 已取消烧录".into());
    }
    protect_online_parameters(&image, &options)?;
    validate_erase_regions(&image, &options)?;
    let executable =
        jlink_executable().ok_or("未找到 J-Link 烧录工具, 请安装 SEGGER J-Link 软件")?;
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let reports = std::env::temp_dir()
        .join("rtlink")
        .join("flash")
        .join(format!(
            "{}-{timestamp}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
    let script = prepare(&image, &options, &reports)?;
    let args = options.command_args(&script);
    let mut tracker = super::progress::FlashProgress::new(
        image
            .segments
            .iter()
            .map(|segment| segment.bytes.len())
            .collect(),
        options.erase_regions.len(),
    );
    progress(&FlashProgressEvent::new(
        FlashProgressStage::Connect,
        None,
        "连接 J-Link 与设备",
    ));
    let (status, text) = super::process::run(&executable, &args, &mut |line| {
        tracker.feed_event(line, progress)
    })?;
    let text = format!(
        "J-Link {status}\nExpected verification segments: {}\nExpected erase regions: {}\n\n{text}",
        image.segments.len(),
        options.erase_regions.len()
    );
    let log = reports.join("flash.log");
    std::fs::write(&log, &text)
        .map_err(|e| crate::transport::diagnostics::io_error("保存烧录日志", &log, &e))?;
    if !verified(
        status.success(),
        &text,
        &image.segments,
        options.erase_regions.len(),
    ) {
        return Err(super::diagnostics::failure(&text, &log));
    }
    progress(&FlashProgressEvent::new(
        FlashProgressStage::Done,
        Some((1, 1)),
        "烧录完成",
    ));
    Ok(log)
}

pub fn erase_with_progress(
    options: FlashOptions,
    range: Option<(u32, u32)>,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<PathBuf, String> {
    erase_with_event(options, range, &|ev| progress(&ev.format_cli()))
}

pub fn erase_with_event(
    options: FlashOptions,
    range: Option<(u32, u32)>,
    progress: &(dyn Fn(&super::FlashProgressEvent) + Send + Sync),
) -> Result<PathBuf, String> {
    use super::{FlashProgressEvent, FlashProgressStage};
    progress(&FlashProgressEvent::new(
        FlashProgressStage::Prepare,
        None,
        "检查 Flash 擦除配置",
    ));
    options.validate()?;
    if let Some((start, end)) = range {
        for region in &options.protected_regions {
            if u64::from(start) < u64::from(region.end) && u64::from(end) > u64::from(region.start)
            {
                return Err(format!(
                    "擦除范围与受保护区间 (0x{:08X}~0x{:08X}) 重叠",
                    region.start,
                    region.end - 1
                ));
            }
        }
    }
    let executable =
        jlink_executable().ok_or("未找到 J-Link 烧录工具, 请安装 SEGGER J-Link 软件")?;
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let reports = std::env::temp_dir()
        .join("rtlink")
        .join("flash")
        .join(format!(
            "erase-{}-{timestamp}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
    std::fs::create_dir_all(&reports)
        .map_err(|e| crate::transport::diagnostics::io_error("创建擦除记录", &reports, &e))?;
    let erase_cmd = match range {
        Some((start, end)) => format!("erase 0x{start:08X}, 0x{end:08X}"),
        None => "erase".into(),
    };
    let script = reports.join("erase.jlink");
    let commands = erase_commands(&options, &erase_cmd);
    std::fs::write(&script, commands)
        .map_err(|e| crate::transport::diagnostics::io_error("保存擦除脚本", &script, &e))?;
    let args = options.command_args(&script);
    let mut tracker = super::progress::EraseProgress::new();
    progress(&FlashProgressEvent::new(
        FlashProgressStage::Connect,
        None,
        "连接 J-Link 与设备",
    ));
    let (status, text) = super::process::run(&executable, &args, &mut |line| {
        tracker.feed_event(line, progress)
    })?;
    let log = reports.join("erase.log");
    std::fs::write(&log, &text)
        .map_err(|e| crate::transport::diagnostics::io_error("保存擦除日志", &log, &e))?;
    if !erased(status.success(), &text) {
        return Err(super::diagnostics::failure(&text, &log));
    }
    progress(&FlashProgressEvent::new(
        FlashProgressStage::Done,
        Some((1, 1)),
        "Flash 擦除完成",
    ));
    Ok(log)
}

fn erase_commands(options: &FlashOptions, erase_cmd: &str) -> String {
    format!(
        "exitonerror 1\nsi {}\n{}speed {}\nconnect\nr\nh\nexec EnableEraseAllFlashBanks\n{erase_cmd}\nr\ng\nqc\n",
        options.interface(),
        options.jtag_script_prefix(),
        options.speed_khz
    )
}

fn erased(success: bool, text: &str) -> bool {
    let Some((_, erase_out)) = text.split_once("J-Link>erase") else {
        return false;
    };
    let lower = text.to_ascii_lowercase();
    success
        && erase_out.contains("Script processing completed.")
        && !lower.contains("error:")
        && !lower.contains("*** error")
        && !lower.contains("erasing failed")
        && !lower.contains("no flash bank within given address range")
        && !erase_out.lines().any(|line| {
            let line = line.trim().to_ascii_lowercase();
            line.contains("failed") || line.contains("cannot") || line.starts_with("error")
        })
}

fn verified(
    success: bool,
    text: &str,
    segments: &[super::image::Segment],
    erase_count: usize,
) -> bool {
    let echoed = text.split_once("J-Link>loadfile ");
    let Some((_, download)) = echoed.or_else(|| text.split_once("Downloading file [")) else {
        return false;
    };
    success
        && !segments.is_empty()
        && download.contains("Script processing completed.")
        && download
            .lines()
            .filter(|line| line.trim().eq_ignore_ascii_case("Verify successful."))
            .count()
            == segments.len()
        && if echoed.is_some() {
            download
                .lines()
                .filter(|line| line.starts_with("J-Link>verifybin "))
                .count()
                == segments.len()
                && download
                    .lines()
                    .filter(|line| line.starts_with("J-Link>erase "))
                    .count()
                    == erase_count
        } else {
            let mut lines = download
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty());
            segments.iter().enumerate().all(|(index, segment)| {
                let Some(file) = lines.find_map(|l| l.strip_prefix("Loading binary file ")) else {
                    return false;
                };
                let read = format!(
                    "Reading {} bytes data from target memory @ 0x{:08X}.",
                    segment.bytes.len(),
                    segment.address
                );
                file.rsplit(['/', '\\']).next() == Some(format!("verify-{index}.bin").as_str())
                    && lines.next().is_some_and(|l| l.eq_ignore_ascii_case(&read))
                    && lines
                        .next()
                        .is_some_and(|l| l.eq_ignore_ascii_case("Verify successful."))
            }) && lines.any(|l| l == "Script processing completed.")
        }
        && !download.lines().any(|line| {
            let line = line.trim().to_ascii_lowercase();
            line.contains("no flash bank within given address range")
                || line.contains("failed")
                || line.contains("cannot")
                || line.starts_with("error")
                || line.contains("*** error")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::DebugInterface;
    use crate::transport::jlink::flash::image::{FirmwareImage, Segment};

    #[test]
    fn commander_without_command_echo_must_verify_every_expected_readback() {
        let segments = [Segment {
            address: 0x08080000,
            bytes: vec![0; 16],
        }];
        let log = "Downloading file [firmware.hex]...\r\nO.K.\r\n\
            Loading binary file C:\\reports\\verify-0.bin\r\r\n\
            Reading 16 bytes data from target memory @ 0x08080000.\r\n\
            Verify successful.\r\nScript processing completed.\n";
        assert!(verified(true, log, &segments, 0));
        assert!(!verified(false, log, &segments, 0));
        for token in [
            "Downloading file [",
            "verify-0.bin",
            "16 bytes",
            "0x08080000",
            "Verify successful.",
            "Script processing completed.",
        ] {
            assert!(
                !verified(true, &log.replace(token, ""), &segments, 0),
                "{token}"
            );
        }
        assert!(!verified(
            true,
            &log.replace("O.K.", "Download failed"),
            &segments,
            0
        ));
        let echoed = "J-Link>loadfile firmware.hex\nJ-Link>verifybin verify-0.bin, 0x08080000\nVerify successful.\nScript processing completed.";
        assert!(verified(true, echoed, &segments, 0));
        assert!(!verified(
            true,
            &echoed.replace("J-Link>verifybin", ""),
            &segments,
            0
        ));
        assert!(!verified(true, echoed, &segments, 1));
        let echoed_with_erase = "J-Link>loadfile firmware.hex\nJ-Link>verifybin verify-0.bin, 0x08080000\nVerify successful.\nJ-Link>erase 0x080C0000, 0x080DFFFF\nErasing done.\nScript processing completed.";
        assert!(verified(true, echoed_with_erase, &segments, 1));
        assert!(!verified(true, echoed_with_erase, &segments, 2));
        assert!(!verified(
            true,
            &echoed_with_erase.replace("Erasing done.", "Erasing failed."),
            &segments,
            1
        ));
    }

    fn sample_image() -> FirmwareImage {
        FirmwareImage {
            binary: true,
            bytes: vec![0xAA, 0xBB, 0xCC, 0xDD],
            segments: vec![Segment {
                address: 0x8000_0400,
                bytes: vec![0xAA, 0xBB, 0xCC, 0xDD],
            }],
        }
    }

    #[test]
    fn jtag_flash_and_erase_include_jtagconf_auto_detect() {
        let options = FlashOptions {
            probe: Some(609_021_416),
            speed_khz: 4000,
            device: "HPM5E3YxGNx".into(),
            transport: Some(DebugInterface::Jtag),
            address: Some(0x8000_0400),
            protected_regions: Vec::new(),
            erase_regions: Vec::new(),
        };
        let dir = std::env::temp_dir().join(format!(
            "rtlink-jtag-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let script = prepare(&sample_image(), &options, &dir).unwrap();
        let content = std::fs::read_to_string(&script).unwrap();
        assert!(
            content.contains("si JTAG\njtagconf -1,-1\nspeed 4000\nconnect\n"),
            "unexpected JTAG flash script:\n{content}"
        );

        let args = options.command_args(&script);
        assert!(
            args.windows(2)
                .any(|pair| pair[0] == "-jtagconf" && pair[1] == "-1,-1"),
            "expected -jtagconf -1,-1 in CLI args: {args:?}"
        );

        let erase_script = erase_commands(&options, "erase");
        assert!(
            erase_script.contains("si JTAG\njtagconf -1,-1\nspeed 4000\nconnect\n"),
            "unexpected JTAG erase script:\n{erase_script}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn swd_flash_omits_jtagconf() {
        let options = FlashOptions {
            probe: Some(123_456_789),
            speed_khz: 4000,
            device: "STM32H745II".into(),
            transport: Some(DebugInterface::Swd),
            address: Some(0x0800_0000),
            protected_regions: Vec::new(),
            erase_regions: Vec::new(),
        };
        let dir = std::env::temp_dir().join(format!(
            "rtlink-swd-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let script = prepare(&sample_image(), &options, &dir).unwrap();
        let content = std::fs::read_to_string(&script).unwrap();
        assert!(content.contains("si SWD\nspeed 4000\nconnect\n"));
        assert!(!content.contains("jtagconf"));

        let args = options.command_args(&script);
        assert!(!args.iter().any(|arg| arg == "-jtagconf"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_an_unexpected_image_before_starting_the_programmer() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("image.bin");
        std::fs::write(&file, [1, 2, 3, 4]).unwrap();
        let options = FlashOptions {
            probe: Some(1),
            device: "test".into(),
            transport: Some(DebugInterface::Swd),
            address: Some(0x0808_0000),
            protected_regions: std::iter::once(0x0808_0000..0x0808_0004).collect(),
            ..Default::default()
        };
        let error = flash_checked_with_progress(&file, options, Some(&"00".repeat(32)), &|_| {})
            .unwrap_err();
        assert!(error.contains("SHA-256"));
    }

    #[test]
    fn erase_verification_rejects_premature_jtagconf_prompt_exit() {
        let aborted = "J-Link>connect\nDevice position in JTAG chain (IRPre,DRPre) <Default>: -1,-1 => Auto-detect\nJTAGConf>\nScript processing completed.\n";
        assert!(!erased(true, aborted));

        let ok = "J-Link>connect\nJ-Link>r\nJ-Link>h\nJ-Link>erase\nErasing done.\nJ-Link>r\nJ-Link>g\nJ-Link>qc\nScript processing completed.\n";
        assert!(erased(true, ok));
    }

    #[test]
    fn erase_progress_reports_connect_compare_erase_and_reset_stages() {
        let mut tracker = super::super::progress::EraseProgress::new();
        let events = std::sync::Mutex::new(Vec::new());
        for line in [
            "J-Link>connect",
            "J-Link>erase 0x080E0000, 0x080FFFFF",
            "Comparing flash   [000%]",
            "Comparing flash   [100%] Done.",
            "Erasing flash     [050%]",
            "Erasing flash     [100%] Done.",
            "Erasing done.",
            "J-Link>r",
            "J-Link>g",
        ] {
            tracker.feed(line, &|msg| events.lock().unwrap().push(msg.to_owned()));
        }
        assert_eq!(
            *events.lock().unwrap(),
            vec![
                "[连接] 连接目标芯片",
                "[擦除 0/100] 擦除 Flash",
                "[比较 0/100] 检查待擦除扇区",
                "[比较 100/100] 检查待擦除扇区",
                "[擦除 50/100] 擦除 Flash",
                "[擦除 100/100] 擦除 Flash",
                "[擦除 100/100] Flash 擦除完成",
                "[复位 0/1] 复位设备",
                "[复位 1/1] 启动设备",
            ]
        );
    }

    #[test]
    fn flash_script_emits_and_validates_extra_erase_regions() {
        let dir = tempfile::tempdir().unwrap();
        let options = FlashOptions {
            probe: Some(123_456_789),
            speed_khz: 4000,
            device: "STM32H745II".into(),
            transport: Some(DebugInterface::Swd),
            address: Some(0x0802_0000),
            protected_regions: vec![
                0x080A_0000..0x080C_0000,
                0x080C_0000..0x080E_0000,
                0x080E_0000..0x0810_0000,
            ],
            erase_regions: vec![0x080C_0000..0x080E_0000, 0x080E_0000..0x0810_0000],
        };
        let image = FirmwareImage {
            binary: true,
            bytes: vec![0x11, 0x22, 0x33, 0x44],
            segments: vec![Segment {
                address: 0x0802_0000,
                bytes: vec![0x11, 0x22, 0x33, 0x44],
            }],
        };
        let script = prepare(&image, &options, dir.path()).unwrap();
        let content = std::fs::read_to_string(&script).unwrap();
        let verify_pos = content.find("verifybin ").unwrap();
        let cal_pos = content.find("erase 0x080C0000, 0x080DFFFF\n").unwrap();
        let log_pos = content.find("erase 0x080E0000, 0x080FFFFF\n").unwrap();
        let reset_pos = content.rfind("r\ng\nqc\n").unwrap();
        assert!(verify_pos < cal_pos && cal_pos < log_pos && log_pos < reset_pos);

        let mut bad_segment_overlap = options.clone();
        bad_segment_overlap.erase_regions = std::iter::once(0x0802_0000..0x0804_0000).collect();
        assert!(prepare(&image, &bad_segment_overlap, dir.path()).is_err());

        let mut bad_partial_protected = options.clone();
        bad_partial_protected.erase_regions = std::iter::once(0x080A_0000..0x080B_0000).collect();
        assert!(prepare(&image, &bad_partial_protected, dir.path()).is_err());

        let mut tracker = super::super::progress::FlashProgress::new(vec![16], 2);
        let events = std::sync::Mutex::new(Vec::new());
        for line in [
            "J-Link>loadfile firmware.bin, 0x08020000",
            "J-Link>verifybin verify-0.bin, 0x08020000",
            "Verify successful.",
            "J-Link>erase 0x080C0000, 0x080DFFFF",
            "Erasing flash [050%]",
            "Erasing done.",
            "J-Link>erase 0x080E0000, 0x080FFFFF",
            "Erasing done.",
            "J-Link>r",
            "J-Link>g",
        ] {
            tracker.feed(line, &|msg| events.lock().unwrap().push(msg.to_owned()));
        }
        assert_eq!(
            *events.lock().unwrap(),
            vec![
                "[下载] 写入与校验固件",
                "[读回校验 0/16] 读回校验 (0/1 段)",
                "[读回校验 16/16] 读回校验 (1/1 段)",
                "[清理 0/2] 清理所选分区 (0/2)",
                "[清理 1/2] 清理所选分区 (1/2)",
                "[清理 2/2] 清理所选分区 (2/2)",
                "[复位 0/1] 复位设备",
                "[复位 1/1] 启动设备",
            ]
        );
    }
}
