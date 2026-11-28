use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug)]
pub struct FlashOptions {
    pub probe: Option<u32>,
    pub speed_khz: u32,
    pub device: String,
    pub address: Option<u32>,
    pub protected_regions: Vec<std::ops::Range<u32>>,
}
impl Default for FlashOptions {
    fn default() -> Self {
        Self {
            probe: None,
            speed_khz: 4000,
            device: "STM32H745II".into(),
            address: None,
            protected_regions: Vec::new(),
        }
    }
}
impl FlashOptions {
    pub fn interface(&self) -> &'static str {
        if self.device.to_ascii_uppercase().starts_with("HPM") {
            "JTAG"
        } else {
            "SWD"
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.probe.is_none_or(|serial| serial == 0) {
            return Err("请选择 J-Link 调试器。".into());
        }
        if !(5..=50000).contains(&self.speed_khz) {
            return Err("调试速度须为 5～50000 kHz。".into());
        }
        if self.device.is_empty()
            || self.device.len() > 128
            || !self
                .device
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-./".contains(c))
        {
            return Err("请填写有效的 J-Link 芯片型号。".into());
        }
        Ok(())
    }
}

pub use rtlink::jlink::jlink_executable;

fn prepare(
    image: &super::image::FirmwareImage,
    options: &FlashOptions,
    directory: &Path,
) -> Result<PathBuf, String> {
    protect_online_parameters(image, options)?;
    std::fs::create_dir_all(directory)
        .map_err(|e| rtcore::diagnostics::io_error("创建烧录记录", directory, &e))?;
    if directory.to_string_lossy().contains(['"', '\n', '\r']) {
        return Err("烧录记录路径含有特殊字符，请修改临时目录后重试。".into());
    }
    let firmware = directory.join(if image.binary {
        "firmware.bin"
    } else {
        "firmware.hex"
    });
    std::fs::write(&firmware, &image.bytes)
        .map_err(|e| rtcore::diagnostics::io_error("准备固件副本", &firmware, &e))?;
    let address = if image.binary {
        format!(", 0x{:08X}", image.segments[0].address)
    } else {
        String::new()
    };
    let mut commands = format!(
        "exitonerror 1\nsi {}\nspeed {}\nconnect\nr\nh\nloadfile \"{}\"{}\n",
        options.interface(),
        options.speed_khz,
        firmware.display(),
        address
    );
    for (index, segment) in image.segments.iter().enumerate() {
        let binary = directory.join(format!("verify-{index}.bin"));
        std::fs::write(&binary, &segment.bytes)
            .map_err(|e| rtcore::diagnostics::io_error("准备校验数据", &binary, &e))?;
        commands.push_str(&format!(
            "verifybin \"{}\", 0x{:08X}\n",
            binary.display(),
            segment.address
        ));
    }
    commands.push_str("r\ng\nqc\n");
    let script = directory.join("flash.jlink");
    std::fs::write(&script, commands)
        .map_err(|e| rtcore::diagnostics::io_error("保存烧录脚本", &script, &e))?;
    Ok(script)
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
                    "固件占用了配置中的存储扇区（0x{:08X}–0x{:08X}），不能烧录。",
                    region.start,
                    region.end - 1
                ));
            }
        }
    }
    Ok(())
}

pub fn flash_with_options(file: &Path, options: FlashOptions) -> Result<PathBuf, String> {
    options.validate()?;
    let image = super::image::read(file, options.address)?;
    protect_online_parameters(&image, &options)?;
    let executable =
        jlink_executable().ok_or("未找到 J-Link 烧录工具，请安装 SEGGER J-Link 软件。")?;
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let reports = std::env::temp_dir()
        .join("abd_foc")
        .join("flash")
        .join(format!(
            "{}-{timestamp}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
    let script = prepare(&image, &options, &reports)?;
    let interface = options.interface().to_owned();
    let args = vec![
        "-device".into(),
        options.device,
        "-if".into(),
        interface,
        "-speed".into(),
        options.speed_khz.to_string(),
        "-autoconnect".into(),
        "1".into(),
        "-NoGui".into(),
        "1".into(),
        "-ExitOnError".into(),
        "1".into(),
        "-SelectEmuBySN".into(),
        options.probe.unwrap().to_string(),
        "-CommandFile".into(),
        script.to_string_lossy().into_owned(),
    ];
    let (status, text) = super::process::run(&executable, &args)?;
    let text = format!(
        "J-Link {status}\nExpected verification segments: {}\n\n{text}",
        image.segments.len()
    );
    let log = reports.join("flash.log");
    std::fs::write(&log, &text)
        .map_err(|e| rtcore::diagnostics::io_error("保存烧录日志", &log, &e))?;
    if !verified(status.success(), &text, image.segments.len()) {
        return Err(super::diagnostics::failure(&text, &log));
    }
    Ok(log)
}

fn verified(success: bool, text: &str, segments: usize) -> bool {
    let Some((_, download)) = text.split_once("J-Link>loadfile ") else {
        return false;
    };
    success
        && segments > 0
        && download.contains("Script processing completed.")
        && download
            .lines()
            .filter(|line| line.trim().eq_ignore_ascii_case("Verify successful."))
            .count()
            == segments
        && download
            .lines()
            .filter(|line| line.starts_with("J-Link>verifybin "))
            .count()
            == segments
        && !download.lines().any(|line| {
            let line = line.trim().to_ascii_lowercase();
            line.contains("failed")
                || line.contains("cannot")
                || line.starts_with("error")
                || line.contains("*** error")
        })
}

#[cfg(test)]
mod tests {
    #[test]
    fn hpm_script_selects_jtag_and_verifies_the_xpi_address() {
        let root = std::env::temp_dir().join(format!("abd-hpm-flash-{}", std::process::id()));
        let image = crate::image::FirmwareImage {
            bytes: vec![1, 2],
            segments: vec![crate::image::Segment {
                address: 0x80000000,
                bytes: vec![1, 2],
            }],
            binary: true,
        };
        let options = super::FlashOptions {
            device: "HPM5E3YxGNx".into(),
            probe: Some(123),
            ..Default::default()
        };
        options.validate().unwrap();
        let script =
            std::fs::read_to_string(super::prepare(&image, &options, &root).unwrap()).unwrap();
        assert!(script.contains("si JTAG\n"));
        assert!(!script.contains("SWD"));
        assert_eq!(script.matches(", 0x80000000\n").count(), 2);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn h745_downloads_cannot_erase_online_parameters() {
        let options = super::FlashOptions {
            protected_regions: std::iter::once(0x0808_0000..0x080a_0000).collect(),
            ..Default::default()
        };
        for (address, bytes, allowed) in [
            (0x0807_ffff, 1, true),
            (0x0807_ffff, 2, false),
            (0x0808_0000, 1, false),
            (0x0809_ffff, 1, false),
            (0x080a_0000, 1, true),
            (0x0816_0000, 1, true),
        ] {
            let image = crate::image::FirmwareImage {
                bytes: vec![0; bytes],
                segments: vec![crate::image::Segment {
                    address,
                    bytes: vec![0; bytes],
                }],
                binary: true,
            };
            assert_eq!(
                super::protect_online_parameters(&image, &options).is_ok(),
                allowed
            );
        }
    }
    use super::*;

    #[test]
    fn standalone_hex_and_bin_prepare_matching_download_and_verify_data() {
        let root = std::env::temp_dir().join(format!(
            "abd-foc-flash-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let source = root.join("standalone image.hex");
        let hex =
            b":020000040800F2\n:020000000102FB\n:020000040810E2\n:020000000304F7\n:00000001FF\n";
        std::fs::write(&source, hex).unwrap();
        let image = super::super::image::read(&source, None).unwrap();
        std::fs::write(&source, b"changed after selection").unwrap();
        let options = FlashOptions {
            probe: Some(123),
            speed_khz: 1000,
            ..Default::default()
        };
        let report = root.join("hex reports");
        let script = prepare(&image, &options, &report).unwrap();
        let commands = std::fs::read_to_string(script).unwrap();
        assert_eq!(std::fs::read(report.join("firmware.hex")).unwrap(), hex);
        assert_eq!(std::fs::read(report.join("verify-0.bin")).unwrap(), [1, 2]);
        assert_eq!(std::fs::read(report.join("verify-1.bin")).unwrap(), [3, 4]);
        assert!(commands.contains("speed 1000\n"));
        assert!(commands.contains(", 0x08000000\n"));
        assert!(commands.contains(", 0x08100000\n"));
        assert_eq!(commands.matches("verifybin").count(), 2);
        assert!(commands.ends_with("r\ng\nqc\n"));
        let source = root.join("standalone.bin");
        std::fs::write(&source, [7, 8, 9]).unwrap();
        assert!(super::super::image::read(&source, None).is_err());
        assert!(super::super::image::read(&source, Some(u32::MAX)).is_err());
        let image = super::super::image::read(&source, Some(0x08100000)).unwrap();
        let report = root.join("bin reports");
        let script = prepare(&image, &options, &report).unwrap();
        let commands = std::fs::read_to_string(script).unwrap();
        assert_eq!(commands.matches(", 0x08100000\n").count(), 2);
        assert_eq!(
            std::fs::read(report.join("firmware.bin")).unwrap(),
            [7, 8, 9]
        );
        assert_eq!(
            std::fs::read(report.join("verify-0.bin")).unwrap(),
            [7, 8, 9]
        );
    }
    #[test]
    fn every_programmed_segment_requires_verified_readback() {
        let text = "J-Link>loadfile image.hex\nO.K.\nJ-Link>verifybin first.bin, 0x08000000\nVerify successful.\nJ-Link>verifybin second.bin, 0x08100000\nVerify successful.\nJ-Link>r\nJ-Link>g\nJ-Link>qc\nScript processing completed.";
        assert!(verified(true, text, 2));
        assert!(!verified(false, text, 2));
        assert!(!verified(true, text, 1));
        assert!(!verified(true, text, 3));
        assert!(!verified(
            true,
            &text.replacen("Verify successful.", "Verify failed.", 1),
            2
        ));
        assert!(!verified(
            true,
            &text.replace("Script processing completed.", ""),
            2
        ));
        assert!(!verified(true, &format!("{text}\nCannot connect"), 2));
        assert!(!verified(true, &text.replace("J-Link>loadfile ", ""), 2));
    }
    #[test]
    fn recovered_reset_error_does_not_override_successful_download_and_readback() {
        let text = "J-Link>r\n****** Error: DAP error while reading AIRCR.\nJ-Link>loadfile image.hex\nO.K.\nJ-Link>verifybin first.bin, 0x08000000\nVerify successful.\nJ-Link>r\nJ-Link>g\nJ-Link>qc\nScript processing completed.";
        assert!(verified(true, text, 1));
        assert!(!verified(false, text, 1));
        assert!(!verified(
            true,
            &format!("{text}\n****** Error: reset failed"),
            1
        ));
    }
    #[test]
    fn explicit_probe_device_and_speed_are_required() {
        assert!(FlashOptions::default().validate().is_err());
        let mut options = FlashOptions {
            probe: Some(123),
            ..Default::default()
        };
        assert!(options.validate().is_ok());
        options.device = "STM32H745II\nr".into();
        assert!(options.validate().is_err());
        options.device = "STM32H745II".into();
        options.speed_khz = 0;
        assert!(options.validate().is_err());
    }
}
