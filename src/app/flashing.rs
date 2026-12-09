use super::{BuildProgress, Workbench, jobs::Outcome};
use crate::gui;
use crate::navigation::Mode;
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct FlashSetup {
    pub file: Option<PathBuf>,
    pub built_digest: Option<String>,
    pub history: Option<crate::store::firmware::FirmwareRecord>,
    pub probes: Vec<u32>,
    pub options: rtlink::flash::FlashOptions,
    pub address: String,
}

impl FlashSetup {
    pub fn set_probes(&mut self, probes: Vec<u32>) {
        self.probes = probes;
        if self
            .options
            .probe
            .is_none_or(|serial| !self.probes.contains(&serial))
        {
            self.options.probe = (self.probes.len() == 1).then(|| self.probes[0]);
        }
    }

    pub fn is_binary(&self) -> bool {
        self.file.as_ref().is_some_and(|file| {
            file.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
        })
    }

    pub fn request(&self) -> Result<(PathBuf, rtlink::flash::FlashOptions), String> {
        let file = self.file.clone().ok_or("请选择固件文件，或先编译工程。")?;
        let mut options = self.options.clone();
        options.validate()?;
        options.address = if self.is_binary() {
            let value = self.address.trim();
            let value = value
                .strip_prefix("0x")
                .or_else(|| value.strip_prefix("0X"))
                .unwrap_or(value);
            Some(
                u32::from_str_radix(value, 16)
                    .map_err(|_| "请输入 BIN 的十六进制烧录地址，如 0x08000000。")?,
            )
        } else {
            None
        };
        Ok((file, options))
    }
}

impl Workbench {
    pub fn refresh_flash_probes(&mut self, ctx: &gui::Context) {
        if self.connected() || self.busy() {
            return;
        }
        self.jobs
            .spawn(Mode::Configure, ctx, "刷新调试器", None, None, || {
                Outcome::FlashProbes(rtlink::jlink::list_probes())
            });
    }

    pub fn choose_flash_file(&mut self, ctx: &gui::Context) {
        self.jobs.spawn(
            Mode::Configure,
            ctx,
            "选择烧录文件",
            None,
            None,
            || match rfd::FileDialog::new()
                .set_title("选择烧录文件")
                .add_filter("固件 HEX / BIN", &["hex", "bin"])
                .pick_file()
            {
                Some(path) => Outcome::FlashFile(path),
                None => Outcome::Cancelled,
            },
        );
    }

    pub fn flash_firmware(&mut self, ctx: &gui::Context) {
        if self.busy() {
            return;
        }
        self.build.last_error = None;
        if self.connected() || self.runtime.ethercat.snapshot.connected {
            self.message("请先断开设备连接，再烧录固件。", true);
            return;
        }
        if let Some(reason) = self
            .configuration
            .project
            .configuration
            .as_ref()
            .and_then(|config| abd_core::bootloader::build_blocker(&config.0))
        {
            self.message(reason, true);
            return;
        }
        let (file, mut options) = match self.build.flash.request() {
            Ok(request) => request,
            Err(error) => {
                self.message(error, true);
                return;
            }
        };
        if let Some(config) = &self.configuration.project.configuration {
            use abd_core::configuration::items;
            let memory = &config.0["memory"];
            if abd_core::communication::enabled(&config.0, "shared_memory") {
                options.protected_regions.push(0x08000000..0x08020000);
                options.protected_regions.push(0x08100000..0x08200000);
            }
            for id in ["parameters", "motion-calibration", "fault-records"] {
                let placement = &memory["placements"][id];
                if let Some(bank) = items(&memory["layout"]["banks"])
                    .iter()
                    .find(|bank| bank["id"] == placement["bankId"])
                {
                    for sector in items(&bank["sectors"])
                        .iter()
                        .filter(|sector| items(&placement["sectorIds"]).contains(&sector["id"]))
                    {
                        if let (Some(base), Some(offset), Some(size)) = (
                            bank["baseAddress"].as_u64(),
                            sector["offsetKiB"].as_u64(),
                            sector["sizeKiB"].as_u64(),
                        ) && let Some((start, end)) = offset
                            .checked_mul(1024)
                            .and_then(|offset| base.checked_add(offset))
                            .and_then(|start| {
                                size.checked_mul(1024)
                                    .and_then(|size| start.checked_add(size))
                                    .map(|end| (start, end))
                            })
                            .filter(|(start, end)| start < end && *end <= u64::from(u32::MAX))
                        {
                            options.protected_regions.push(start as u32..end as u32);
                        }
                    }
                }
            }
        }
        let history = self.build.flash.history.clone();
        let (progress_tx, progress_rx) = std::sync::mpsc::channel();
        let repaint = ctx.clone();
        self.jobs.spawn(
            Mode::Configure,
            ctx,
            "烧录固件",
            Some(BuildProgress::for_flash()),
            Some(progress_rx),
            move || {
                if let Some(record) = history {
                    match record.verify(&crate::store::firmware::directory()) {
                        Ok(verified) if verified == file => {}
                        Ok(_) => {
                            return Outcome::Failed("所选固件已变化，请重新选择历史记录。".into());
                        }
                        Err(error) => return Outcome::Failed(error),
                    }
                }
                let progress = |line: &str| {
                    let _ = progress_tx.send(line.to_owned());
                    repaint.request_repaint();
                };
                match rtlink::flash::flash_with_progress(&file, options, &progress) {
                    Ok(log) => Outcome::Flashed(log),
                    Err(error) => Outcome::Failed(error),
                }
            },
        );
    }
}
