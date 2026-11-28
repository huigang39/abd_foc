use super::{Workbench, jobs::Outcome};
use crate::navigation::Mode;
use eframe::egui;
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct FlashSetup {
    pub file: Option<PathBuf>,
    pub built_digest: Option<String>,
    pub history: Option<rtstore::firmware::FirmwareRecord>,
    pub probes: Vec<u32>,
    pub options: rtflash::FlashOptions,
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

    pub fn request(&self) -> Result<(PathBuf, rtflash::FlashOptions), String> {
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
    pub fn refresh_flash_probes(&mut self, ctx: &egui::Context) {
        if self.connected() || self.busy() {
            return;
        }
        self.jobs
            .spawn(Mode::Configure, ctx, "刷新调试器", None, None, || {
                Outcome::FlashProbes(rtlink::jlink::list_probes())
            });
    }

    pub fn choose_flash_file(&mut self, ctx: &egui::Context) {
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

    pub fn flash_firmware(&mut self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        if self.connected() || self.ethercat.snapshot.connected {
            self.message("请先断开设备连接，再烧录固件。", true);
            return;
        }
        let (file, mut options) = match self.flash.request() {
            Ok(request) => request,
            Err(error) => {
                self.message(error, true);
                return;
            }
        };
        if let Some(config) = &self.project.configuration {
            use rtcore::configuration::items;
            let memory = &config.0["memory"];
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
        let history = self.flash.history.clone();
        self.jobs.spawn(
            Mode::Configure,
            ctx,
            "烧录固件",
            None,
            None,
            move || {
                if let Some(record) = history {
                    match record.verify(&rtstore::firmware::directory()) {
                        Ok(verified) if verified == file => {}
                        Ok(_) => {
                            return Outcome::Failed("所选固件已变化，请重新选择历史记录。".into());
                        }
                        Err(error) => return Outcome::Failed(error),
                    }
                }
                match rtflash::flash_with_options(&file, options) {
                    Ok(log) => Outcome::Flashed(log),
                    Err(error) => Outcome::Failed(error),
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_images_do_not_require_a_project_and_bin_requires_an_address() {
        let mut setup = FlashSetup {
            file: Some("external.hex".into()),
            ..Default::default()
        };
        setup.set_probes(vec![123]);
        assert!(setup.request().is_ok());
        setup.file = Some("external.bin".into());
        assert!(setup.request().is_err());
        setup.address = "0x08100000".into();
        assert_eq!(setup.request().unwrap().1.address, Some(0x08100000));
        setup.address = "0x100000000".into();
        assert!(setup.request().is_err());
    }
    #[test]
    fn multiple_probes_require_a_choice_and_refresh_preserves_it() {
        let mut setup = FlashSetup::default();
        setup.set_probes(vec![123, 456]);
        assert_eq!(setup.options.probe, None);
        setup.options.probe = Some(456);
        setup.set_probes(vec![123, 456]);
        assert_eq!(setup.options.probe, Some(456));
        setup.set_probes(vec![]);
        assert_eq!(setup.options.probe, None);
    }
}
