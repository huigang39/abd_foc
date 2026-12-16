use crate::daemon::parameters::word;
use actuator_model::status::{DiagnosticFrame, StorageUsage};
use std::collections::BTreeMap;

const REGIONS: [&str; 3] = ["parameters", "motion-calibration", "fault-records"];

fn valid(usage: StorageUsage) -> bool {
    usage.capacity_bytes != 0
        && usage.written_bytes <= usage.capacity_bytes
        && usage.address.checked_add(usage.capacity_bytes).is_some()
}

pub(super) fn from_mailbox(reply: &[u8; 256]) -> BTreeMap<String, StorageUsage> {
    let mut storage = BTreeMap::new();
    if word(reply, 50) != 0x3250_4b42 {
        return storage;
    }
    for (i, name) in REGIONS.iter().enumerate() {
        if i == 0 && word(reply, 46) != 0x3150_4b42 {
            continue;
        }
        if word(reply, 59) == 0x314a_4b42 && word(reply, 60) & (0x100 << i) == 0 {
            continue;
        }
        let (address, capacity, written) = [(52, 48, 47), (53, 54, 55), (56, 57, 58)][i];
        let usage = StorageUsage {
            address: word(reply, address),
            capacity_bytes: word(reply, capacity),
            written_bytes: word(reply, written),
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
    for (region, entry) in REGIONS.into_iter().zip(report[8..].chunks_exact(8)) {
        let counts = word(entry, 1);
        let usage = StorageUsage {
            address: word(entry, 0),
            capacity_bytes: (counts & 0xffff) * 32,
            written_bytes: (counts >> 16) * 32,
        };
        if valid(usage) {
            frame.storage.insert(region.to_owned(), usage);
        }
    }
}
