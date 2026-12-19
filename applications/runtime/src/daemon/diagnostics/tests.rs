use super::*;

#[test]
fn decode_channel_statistics_and_interrupt_times() {
    let mut raw = [0u8; 148];
    let mut put = |idx: usize, val: u32| {
        raw[idx * 4..idx * 4 + 4].copy_from_slice(&val.to_le_bytes());
    };
    put(0, 0x3147_4444);
    put(2, 1 << 22);
    put(4, 125_400);
    put(9, 45);
    put(10, (1 << 8) | 0x3F);
    put(11, (64 << 16) | 4);
    put(12, 8_200);
    put(17, 220);
    put(18, (1 << 8) | 0x37);
    put(19, 1_000 << 16);
    put(20, 0x324d_4954);
    put(21, 7_200);
    put(22, 8_800);
    put(23, 10_000);
    put(24, 7_360);
    put(25, 64);
    put(26, 20_400);
    put(27, 15_625);
    put(28, 0);
    put(36, 400_000_000);

    let frame = codec::decode(1, &raw).unwrap();
    assert_eq!(frame.faults, 1 << 22);
    assert_eq!(frame.channels[0].valid_frames, 125400);
    assert_eq!(frame.channels[0].device_status, 4);
    assert_eq!(frame.channels[1].sample_period_us, 1000);
    assert_eq!(frame.timing.unwrap().average_ns, 18400);
    assert!(codec::decode(1, &raw[..116]).is_err());
    raw[0] = 0;
    assert!(codec::decode(1, &raw).is_err());
}

#[test]
fn canfd_incomplete_cycle_cannot_reuse_old_slices() {
    let mut device = DeviceDiagnostics::default();
    let slice = |index: u8, value: u32| {
        let mut packet = [0u8; 44];
        packet[0] = 0x90;
        packet[1] = index;
        if index == 0 {
            packet[4..8].copy_from_slice(&0x3147_4444u32.to_le_bytes());
            packet[12..16].copy_from_slice(&value.to_le_bytes());
        }
        packet
    };
    for index in 0..4 {
        device.receive_canfd(&slice(index, 7));
    }
    assert_eq!(device.active_masks(), (7, 0));
    for index in [0, 2, 3] {
        device.receive_canfd(&slice(index, 9));
    }
    assert_eq!(device.active_masks(), (7, 0));
    for index in 0..4 {
        device.receive_canfd(&slice(index, 11));
    }
    assert_eq!(device.active_masks(), (11, 0));
    device.reset();
    assert_eq!(device.active_masks(), (0, 0));
    assert!(device.snapshot()["sample"].is_null());
}

#[test]
fn stale_sample_remains_visible_without_overriding_live_faults() {
    let mut device = DeviceDiagnostics::default();
    device.accept(DiagnosticFrame {
        faults: 9,
        warnings: 2,
        ..Default::default()
    });
    device.latest.as_mut().unwrap().1 -= Duration::from_secs(3);
    assert_eq!(device.active_masks(), (0, 0));
    let snapshot = device.snapshot();
    assert_eq!(snapshot["stale"], true);
    assert_eq!(snapshot["sample"]["faults"], 9);
}

#[test]
fn mailbox_checks_session_crc_boot_and_timing_scale() {
    use std::cell::{Cell, RefCell};

    let mut device = DeviceDiagnostics::default();
    let profile = DeviceProfile {
        diagnostics: json!({"parametersAddress":"0x2000"}),
        ..Default::default()
    };
    let buffer = RefCell::new([0u8; 512]);
    let boot = Cell::new(10u32);
    let valid = Cell::new(false);
    let writes = Cell::new(0u32);
    let write = |addr: u32, data: &[u8]| {
        let offset = (addr - 0x2000) as usize;
        buffer.borrow_mut()[offset..offset + data.len()].copy_from_slice(data);
        writes.set(writes.get() + 1);
        Ok(())
    };
    let read = |addr: u32, data: &mut [u8]| {
        if addr == 0x2000 {
            for (word, value) in [0x3152_4150u32, 1, boot.get(), 512].into_iter().enumerate() {
                data[word * 4..word * 4 + 4].copy_from_slice(&value.to_le_bytes());
            }
        } else {
            assert_eq!(addr, 0x2050);
            let mem = buffer.borrow();
            let request = &mem[16..80];
            assert_eq!(crc32fast::hash(&request[..60]).to_le_bytes(), request[60..]);
            assert_eq!(request[8], 8);
            data[..4].copy_from_slice(&request[..4]);
            data[4] = 1;
            data[8..12].copy_from_slice(&boot.get().to_le_bytes());
            data[176..180].copy_from_slice(&request[4..8]);
            data[180..184].copy_from_slice(&request[60..64]);
            for (index, value) in [
                (0, 0x3147_4444u32),
                (2, 3),
                (20, 0x324d_4954),
                (21, 6000),
                (27, 10),
                (36, 400000000),
            ] {
                let offset = 28 + index * 4;
                data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            }
            data[184..244].copy_from_slice(&storage_reply()[184..244]);
            let crc = crc32fast::hash(&data[..252]);
            data[252..].copy_from_slice(&(crc ^ u32::from(!valid.get())).to_le_bytes());
        }
        Ok(())
    };
    device.poll_via_raw(&profile, read, write);
    assert!(device.latest.is_none());
    boot.set(11);
    valid.set(true);
    device.poll_via_raw(&profile, read, write);
    assert!(device.latest.is_none());
    device.poll_via_raw(&profile, read, write);
    assert_eq!(device.active_masks(), (3, 0));
    let sample = &device.snapshot()["sample"];
    assert_eq!(sample["boot"], 11);
    assert_eq!(sample["timing"]["latestUs"], 15.0);
    assert_eq!(sample["storage"]["parameters"]["writtenBytes"], 800);
    assert_eq!(sample["storage"]["motion-calibration"]["writtenBytes"], 0);
    assert_eq!(sample["storage"]["fault-records"]["writtenBytes"], 4096);
    device.poll_via_raw(&profile, read, write);
    assert_eq!(writes.get(), 4);
    device.reset();
    assert!(device.snapshot()["sample"].is_null());
}

fn storage_reply() -> [u8; 256] {
    let mut reply = [0; 256];
    let words = [
        0x3150_4b42u32,
        800,
        4096,
        4096,
        0x3250_4b42,
        768,
        0x800f_d000,
        0x800f_e000,
        4096,
        0,
        0x800f_f000,
        4096,
        4096,
        0x314a_4b42,
        0x700,
        0,
        1,
    ];
    for (bytes, word) in reply[184..].chunks_exact_mut(4).zip(words) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    reply
}

#[test]
fn flash_usage_ignores_missing_busy_and_invalid_regions_independently() {
    let reply = storage_reply();
    let usage = storage::from_mailbox(&reply);
    assert_eq!(usage.len(), 3);
    assert_eq!(usage["parameters"].address, 0x800f_d000);
    assert_eq!(usage["parameters"].capacity_bytes, 4096);
    assert_eq!(usage["parameters"].written_bytes, 800);
    for (index, value, region) in [
        (46, 0u32, "parameters"),
        (48, 0, "parameters"),
        (54, 0, "motion-calibration"),
        (55, u32::MAX, "motion-calibration"),
        (56, 0xffff_ff00, "fault-records"),
        (58, 4097, "fault-records"),
        (60, 0x300, "fault-records"),
    ] {
        let mut invalid = reply;
        invalid[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
        let partial = storage::from_mailbox(&invalid);
        assert_eq!(partial.len(), 2);
        assert!(!partial.contains_key(region));
    }
    assert!(storage::from_mailbox(&[0; 256]).is_empty());
}

#[test]
fn flash_usage_detects_readonly_partitions_from_bits_errors_and_unrecognized_data() {
    let mut reply = storage_reply();
    let healthy = storage::from_mailbox(&reply);
    assert!(!healthy["parameters"].readonly);
    assert!(!healthy["motion-calibration"].readonly);
    assert!(!healthy["fault-records"].readonly);

    // Written bytes > 0 with generation == 0 flags readonly on legacy firmware.
    reply[55 * 4..56 * 4].copy_from_slice(&4096u32.to_le_bytes());
    reply[61 * 4..62 * 4].copy_from_slice(&0u32.to_le_bytes());
    reply[62 * 4..63 * 4].copy_from_slice(&0u32.to_le_bytes());
    let legacy_ro = storage::from_mailbox(&reply);
    assert!(legacy_ro["motion-calibration"].readonly);
    assert!(legacy_ro["fault-records"].readonly);

    // Valid calibration generation >= 1 with written bytes > 0 is writable.
    reply[61 * 4..62 * 4].copy_from_slice(&3u32.to_le_bytes());
    reply[62 * 4..63 * 4].copy_from_slice(&1u32.to_le_bytes());
    let restored = storage::from_mailbox(&reply);
    assert!(!restored["motion-calibration"].readonly);
    assert!(!restored["fault-records"].readonly);

    // Explicit firmware readonly flags (0x800 / 0x1000) or parameter readonly bit (word 6 bit 1).
    reply[6 * 4..7 * 4].copy_from_slice(&2u32.to_le_bytes());
    reply[60 * 4..61 * 4].copy_from_slice(&(0x700u32 | 0x800u32 | 0x1000u32).to_le_bytes());
    let flagged = storage::from_mailbox(&reply);
    assert!(flagged["parameters"].readonly);
    assert!(flagged["motion-calibration"].readonly);
    assert!(flagged["fault-records"].readonly);

    // backup_error == 1 also flags calibration readonly.
    reply[60 * 4..61 * 4].copy_from_slice(&(0x700u32 | 1u32).to_le_bytes());
    let erred = storage::from_mailbox(&reply);
    assert!(erred["motion-calibration"].readonly);
}

#[test]
fn canfd_flash_usage_matches_mailbox_only_after_complete_cycle() {
    let mut slices = canfd::DiagnosticsSlices::default();
    let mut last = [0u8; 64];
    last[0] = 0x90;
    last[1] = 3;
    let words = [
        0x3155_5346u32,
        8,
        0x800f_d000,
        (25 << 16) | 128,
        0x800f_e000,
        128,
        0x800f_f000,
        (128 << 16) | 128,
    ];
    for (bytes, word) in last[32..].chunks_exact_mut(4).zip(words) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    assert!(slices.receive(&last).is_none());
    let mut cycle = |tail: &[u8]| {
        let mut packet = [0u8; 48];
        packet[0] = 0x90;
        packet[4..8].copy_from_slice(&0x3147_4444u32.to_le_bytes());
        for index in 0..3 {
            packet[1] = index;
            assert!(slices.receive(&packet).is_none());
            packet[4..8].fill(0);
        }
        slices.receive(tail).unwrap()
    };
    let frame = cycle(&last);
    assert_eq!(frame.boot, 8);
    assert_eq!(frame.storage, storage::from_mailbox(&storage_reply()));
    assert!(cycle(&last[..48]).storage.is_empty());
    last[32] ^= 1;
    assert!(cycle(&last).storage.is_empty());
}

#[test]
fn decodes_snd1_sound_diagnostics_and_current_limit() {
    let mut bytes = [0u8; 148];
    bytes[0..4].copy_from_slice(&0x3147_4444u32.to_le_bytes());
    bytes[29 * 4..30 * 4].copy_from_slice(&0x3144_4e53u32.to_le_bytes());
    bytes[30 * 4..31 * 4].copy_from_slice(&4.5f32.to_le_bytes());
    bytes[31 * 4..32 * 4].copy_from_slice(&28.0f32.to_le_bytes());
    bytes[32 * 4..33 * 4].copy_from_slice(&33.234f32.to_le_bytes());
    let frame = codec::decode(1, &bytes).unwrap();
    let sound = frame.sound.expect("SND1 decoded");
    assert!((sound.amplitude_a - 4.5).abs() < 1e-5);
    assert!((sound.available_a - 28.0).abs() < 1e-5);
    assert!((sound.current_limit_a - 33.234).abs() < 1e-3);
}
