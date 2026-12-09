use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug)]
pub struct FlashOptions {
    pub probe: Option<u32>,
    pub speed_khz: u32,
    pub device: String,
    pub transport: Option<crate::platforms::DebugInterface>,
    pub address: Option<u32>,
    pub protected_regions: Vec<std::ops::Range<u32>>,
}
impl Default for FlashOptions {
    fn default() -> Self {
        Self {
            probe: None,
            speed_khz: 4000,
            device: "STM32H745II".into(),
            transport: None,
            address: None,
            protected_regions: Vec::new(),
        }
    }
}
impl FlashOptions {
    pub fn interface(&self) -> &'static str {
        self.transport
            .or_else(|| {
                crate::platforms::registry()
                    .platforms
                    .iter()
                    .find(|p| p.debug.device.eq_ignore_ascii_case(&self.device))
                    .map(|p| p.debug.interface)
            })
            .map_or("未选择", |p| p.name())
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.interface() == "未选择" {
            return Err("当前芯片未声明调试接口，请选择 SWD 或 JTAG。".into());
        }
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

pub use crate::jlink::jlink_executable;

fn prepare(
    image: &super::image::FirmwareImage,
    options: &FlashOptions,
    directory: &Path,
) -> Result<PathBuf, String> {
    protect_online_parameters(image, options)?;
    std::fs::create_dir_all(directory)
        .map_err(|e| crate::diagnostics::io_error("创建烧录记录", directory, &e))?;
    if directory.to_string_lossy().contains(['"', '\n', '\r']) {
        return Err("烧录记录路径含有特殊字符，请修改临时目录后重试。".into());
    }
    let firmware = directory.join(if image.binary {
        "firmware.bin"
    } else {
        "firmware.hex"
    });
    std::fs::write(&firmware, &image.bytes)
        .map_err(|e| crate::diagnostics::io_error("准备固件副本", &firmware, &e))?;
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
            .map_err(|e| crate::diagnostics::io_error("准备校验数据", &binary, &e))?;
        commands.push_str(&format!(
            "verifybin \"{}\", 0x{:08X}\n",
            binary.display(),
            segment.address
        ));
    }
    commands.push_str("r\ng\nqc\n");
    let script = directory.join("flash.jlink");
    std::fs::write(&script, commands)
        .map_err(|e| crate::diagnostics::io_error("保存烧录脚本", &script, &e))?;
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
    flash_with_progress(file, options, &|_| {})
}

pub fn flash_with_progress(
    file: &Path,
    options: FlashOptions,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<PathBuf, String> {
    progress("[准备] 检查固件与烧录配置");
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
    let mut tracker = super::progress::FlashProgress::new(
        image
            .segments
            .iter()
            .map(|segment| segment.bytes.len())
            .collect(),
    );
    progress("[连接] 连接 J-Link 与设备");
    let (status, text) =
        super::process::run(&executable, &args, &mut |line| tracker.feed(line, progress))?;
    let text = format!(
        "J-Link {status}\nExpected verification segments: {}\n\n{text}",
        image.segments.len()
    );
    let log = reports.join("flash.log");
    std::fs::write(&log, &text)
        .map_err(|e| crate::diagnostics::io_error("保存烧录日志", &log, &e))?;
    if !verified(status.success(), &text, image.segments.len()) {
        return Err(super::diagnostics::failure(&text, &log));
    }
    progress("[完成 1/1] 烧录完成");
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
