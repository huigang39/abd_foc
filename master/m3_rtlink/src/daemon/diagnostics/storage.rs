use crate::daemon::sdo::word;
use rt_shared::model::status::{DiagnosticFrame, StorageUsage};
use std::collections::BTreeMap;

const REGIONS: [&str; 3] = ["parameters", "motion-calibration", "fault-records"];

fn valid(usage: StorageUsage) -> bool {
    usage.capacity_bytes != 0
        && usage.written_bytes <= usage.capacity_bytes
        && usage.address.checked_add(usage.capacity_bytes).is_some()
}

pub(super) fn from_mailbox(reply: &[u8; 256]) -> BTreeMap<String, StorageUsage> {
    let mut storage = BTreeMap::new();
    if word(reply, 50) != 0x3150_4b42 {
        return storage;
    }
    let has_backup = word(reply, 59) == 0x314a_4b42;
    let backup_flags = if has_backup { word(reply, 60) } else { 0 };
    let backup_error = backup_flags & 0xff;
    for (i, name) in REGIONS.iter().enumerate() {
        if i == 0 && word(reply, 46) != 0x3150_4b42 {
            continue;
        }
        if has_backup && backup_flags & (0x100 << i) == 0 {
            continue;
        }
        let (address, capacity, written) = [(52, 48, 47), (53, 54, 55), (56, 57, 58)][i];
        let written_bytes = word(reply, written);
        let readonly = match i {
            0 => (word(reply, 6) & 2) != 0,
            1 if has_backup => {
                (backup_flags & 0x800) != 0
                    || backup_error == 1
                    || (word(reply, 61) == 0 && written_bytes > 0)
            }
            2 if has_backup => {
                (backup_flags & 0x1000) != 0 || (word(reply, 62) == 0 && written_bytes > 0)
            }
            _ => false,
        };
        let usage = StorageUsage {
            address: word(reply, address),
            capacity_bytes: word(reply, capacity),
            written_bytes,
            readonly,
        };
        if valid(usage) {
            storage.insert((*name).to_owned(), usage);
        }
    }
    storage
}

pub(super) fn apply_canfd(frame: &mut DiagnosticFrame, last_slice: &[u8]) {
    let Some(report) = last_slice.get(32..64) else {
        return;
    };
    if word(report, 0) != 0x3155_5346 {
        return;
    }
    frame.boot = word(report, 1);
    for (region, entry) in REGIONS.into_iter().zip(report[8..].as_chunks::<8>().0) {
        let counts = word(entry, 1);
        let usage = StorageUsage {
            address: word(entry, 0),
            capacity_bytes: (counts & 0xffff) * 32,
            written_bytes: (counts >> 16) * 32,
            readonly: false,
        };
        if valid(usage) {
            frame.storage.insert(region.to_owned(), usage);
        }
    }
}
