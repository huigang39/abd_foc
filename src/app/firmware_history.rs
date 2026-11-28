use super::Workbench;
use rtstore::firmware::{self, FirmwareRecord};

impl Workbench {
    pub(crate) fn refresh_firmware_history(&mut self) {
        let root = firmware::directory();
        let mut previous = vec![self.build_directory()];
        let workspace = rtcore::paths::workspace_root();
        for directory in [workspace.join("target/firmware"), workspace.join("project")] {
            if let Ok(entries) = std::fs::read_dir(directory) {
                for entry in entries.flatten() {
                    if entry.path().is_dir() {
                        previous.push(entry.path());
                    }
                }
            }
        }
        self.firmware_history_error = None;
        for directory in previous {
            if let Err(error) = firmware::import_previous(&root, &directory) {
                self.firmware_history_error = Some(error);
            }
        }
        match firmware::scan(&root) {
            Ok(catalog) => {
                self.firmware_history = catalog.records;
                if !catalog.warnings.is_empty() {
                    self.firmware_history_error = Some(catalog.warnings.join("\n"));
                }
            }
            Err(error) => self.firmware_history_error = Some(error),
        }
    }

    pub(crate) fn select_firmware_record(&mut self, record: &FirmwareRecord) {
        match record.verify(&firmware::directory()) {
            Ok(hex) => {
                self.flash.file = Some(hex);
                self.flash.built_digest = record.fingerprint.clone();
                self.flash.history = Some(record.clone());
                self.flash.address.clear();
                self.flash.options.device = record
                    .mcu(&firmware::directory())
                    .ok()
                    .flatten()
                    .map(|mcu| rtlink::jlink::Target::for_mcu(&mcu).device().to_owned())
                    .unwrap_or_default();
            }
            Err(error) => self.message(error, true),
        }
    }

    pub(crate) fn restore_matching_firmware(&mut self) {
        let fingerprint = firmware::fingerprint(&self.project);
        if let Some((record, hex)) = self
            .firmware_history
            .iter()
            .filter(|r| r.fingerprint.as_deref() == Some(fingerprint.as_str()))
            .find_map(|r| {
                r.verify(&firmware::directory())
                    .ok()
                    .map(|path| (r.clone(), path))
            })
        {
            self.firmware_hex = Some(hex);
            self.firmware_digest = Some(fingerprint);
            self.firmware_usage = read_flash_usage(&record, &firmware::directory());
            if self.flash.file.is_none() || self.flash.built_digest.is_some() {
                self.select_firmware_record(&record);
            }
        }
    }
}

pub(super) fn read_flash_usage(
    record: &FirmwareRecord,
    root: &std::path::Path,
) -> Option<codeforge::FlashUsage> {
    let path = record.folder(root).ok()?.join("manifest.json");
    let manifest = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    codeforge::flash_usage(&manifest)
}
