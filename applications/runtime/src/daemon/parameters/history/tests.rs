use super::*;
use std::cell::RefCell;

fn record(id: u32, ty: u32, body: &[u8]) -> Vec<u8> {
    let mut bytes: Vec<u8> = [id, 0, ty, body.len() as u32, 1, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    bytes.extend_from_slice(body);
    bytes
}

fn put(buf: &mut [u8], start: usize, words: &[u32]) {
    for (i, v) in words.iter().enumerate() {
        buf[(start + i) * 4..(start + i + 1) * 4].copy_from_slice(&v.to_le_bytes());
    }
}

fn replay(region: u32, requested: Option<u64>, payload: &[u8], bad: bool) -> Result<Value, String> {
    let entries = vec![
        json!({"parameterId":0x1240,"label":"正向残余","unit":"N*m","value":999}),
        json!({"parameterId":0x1110,"label":"电阻","unit":"Ω","value":-1}),
    ];
    let mut client = Client {
        entries: Some(entries.clone()),
        boot: 42,
        revision: 52,
        generation: 17,
        ..Default::default()
    };
    let rx = enqueue(&mut client, region, requested);
    let mem = RefCell::new([0u8; 512]);
    put(&mut *mem.borrow_mut(), 0, &[0x3152_4150, 1, 42, 512]);
    let checksum = crc32_ieee(payload);
    for _ in 0..50 {
        client.tick(
            0,
            77,
            |address, out| {
                let start = address as usize;
                out.copy_from_slice(&mem.borrow()[start..start + out.len()]);
                Ok(())
            },
            |address, data| {
                let start = address as usize;
                mem.borrow_mut()[start..start + data.len()].copy_from_slice(data);
                Ok(())
            },
        );
        if !client.running() {
            break;
        }
        let mut bytes = mem.borrow_mut();
        let (prefix, body) = bytes.split_at_mut(80);
        let req = &prefix[16..];
        let resp = &mut body[..256];
        resp.fill(0);
        assert_eq!(word(req, 15), crc32_ieee(&req[..60]));
        assert_eq!(word(req, 3), region);
        assert_eq!(word(req, 8), 42);
        put(resp, 0, &[word(req, 0), 1, 42]);
        let idx = word(req, 4);
        let len = payload.len() as u32;
        match word(req, 2) {
            HISTORY => {
                let n = 4.min(5 - idx);
                put(resp, 7, &[0x3154_5348, region, 5, idx, n]);
                for i in 0..n {
                    let slot = idx + i;
                    let (status, lo, hi) = match slot {
                        0 => (1, 9, 0x20_0000),
                        2 => (2, 10, 0x20_0000),
                        4 => (1, 7, 0),
                        _ => (0, 0, 0),
                    };
                    put(
                        resp,
                        12 + 8 * i as usize,
                        &[slot, status, lo, hi, len, checksum],
                    );
                }
            }
            READ => {
                assert_eq!(idx, if requested == Some(7) { 4 } else { 0 });
                let offset = word(req, 5);
                let count = (len - offset).min(112);
                put(
                    resp,
                    7,
                    &[
                        0x3144_5348,
                        region,
                        idx,
                        word(req, 6),
                        word(req, 7),
                        len,
                        offset,
                        count,
                        checksum,
                    ],
                );
                resp[64..64 + count as usize]
                    .copy_from_slice(&payload[offset as usize..(offset + count) as usize]);
                if bad {
                    resp[64] ^= 1;
                }
            }
            other => panic!("unexpected operation {other}"),
        }
        put(resp, 44, &[77, word(req, 15)]);
        let crc = crc32_ieee(&resp[..252]);
        put(resp, 63, &[crc]);
    }
    assert!(!client.running());
    assert_eq!(client.generation, 17);
    assert_eq!(client.revision, 52);
    assert_eq!(client.entries.as_ref().unwrap(), &entries);
    assert!(!client.failed);
    rx.try_recv().unwrap()?.view(&entries)
}

#[test]
fn reads_paged_snapshots_without_substituting_live_sdo_values() {
    let mut calibration = record(0x6104, 1, &(-0.375f32).to_le_bytes());
    for id in 0x9101..=0x9103 {
        calibration.extend(record(id, 1, &(-1f32).to_le_bytes()));
    }
    calibration.extend(record(0x9109, 1, &31f32.to_le_bytes()));
    let report = replay(1, None, &calibration, false).unwrap();
    assert_eq!(report["invalid"], 1);
    assert_eq!(report["versions"].as_array().unwrap().len(), 2);
    assert_eq!(report["sequence"], "9007199254741001");
    assert_eq!(report["rows"][0]["index"], "0x1240");
    assert_eq!(report["rows"][0]["label"], "正向残余");
    assert_eq!(report["rows"][0]["value"], "-0.375");
    assert_eq!(report["rows"][0]["unit"], "N·m");
    assert_eq!(report["rows"][1]["label"], "电角度零位");
    let params = record(0x7003, 1, &2.25f32.to_le_bytes());
    let report = replay(0, Some(7), &params, false).unwrap();
    assert_eq!(report["sequence"], "7");
    assert_eq!(report["rows"][0]["value"], "2.25");
    assert_eq!(report["rows"][0]["label"], "电阻");
}

#[test]
fn device_log_preserves_counters_and_decodes_events() {
    let mut log = record(0xa020, 4, &u64::MAX.to_le_bytes());
    log.extend(record(0xa016, 4, &668_238_604u64.to_le_bytes()));
    log.extend(record(0xa017, 4, &51_714_970u64.to_le_bytes()));
    log.extend(record(0xa025, 3, &5u32.to_le_bytes()));
    log.extend(record(0xa003, 3, &17u32.to_le_bytes()));
    log.extend(record(0xa028, 3, &0xff43u32.to_le_bytes()));
    let report = replay(2, None, &log, false).unwrap();
    assert_eq!(report["rows"].as_array().unwrap().len(), 6);
    assert_eq!(report["rows"][0]["value"], "故障或警告变化 (5)");
    assert_eq!(report["rows"][1]["label"], "故障字 · 执行器");
    assert_eq!(report["rows"][1]["value"], "0x0011");
    assert_eq!(report["rows"][2]["value"], "668.238604");
    assert_eq!(report["rows"][2]["unit"], "s");
    assert_eq!(report["rows"][3]["value"], "51.71497");
    assert_eq!(report["rows"][3]["unit"], "s");
    assert_eq!(report["rows"][4]["label"], "本次运行时长");
    assert_eq!(report["rows"][4]["value"], "18446744073709.551615");
    assert_eq!(report["rows"][4]["unit"], "s");
    assert_eq!(report["rows"][5]["label"], "故障码");
    assert_eq!(
        report["rows"][5]["value"],
        "0xFF43 · 摩擦辨识 · 电流或速度超过辨识限制"
    );
}

#[test]
fn expired_corrupt_and_overwritten_snapshots_do_not_poison_the_live_cache() {
    let payload = record(0x9101, 1, &1f32.to_le_bytes());
    assert!(
        replay(1, None, &payload, true)
            .unwrap_err()
            .contains("校验失败")
    );
    assert!(
        replay(1, Some(6), &payload, false)
            .unwrap_err()
            .contains("覆盖")
    );
    assert!(replay(1, None, &payload[..27], false).is_err());
    assert!(records::decode(&payload.repeat(2), &[]).is_err());
    let mut client = Client {
        entries: Some(vec![]),
        ..Default::default()
    };
    let rx = enqueue(&mut client, 1, None);
    client.job.as_mut().unwrap().started = Instant::now() - TIMEOUT;
    client.expire();
    assert!(rx.try_recv().unwrap().is_err());
    assert!(client.entries.is_some() && !client.failed && !client.running());
}

#[test]
fn mapped_log_codes_use_the_saved_detector_not_the_new_project() {
    for (wire, original, expected) in [
        (
            0x5555u32,
            0xff43u32,
            "0x5555 · 摩擦辨识 · 电流或速度超过辨识限制",
        ),
        (0x8110u32, 0x8110u32, "0x8110 · 监控 · 控制指令超时或无效"),
        (0xff43, 0, "0xFF43"),
    ] {
        let mut log = record(0xa028, 3, &wire.to_le_bytes());
        log.extend(record(0xa029, 3, &original.to_le_bytes()));
        let report = replay(2, None, &log, false).unwrap();
        assert_eq!(report["rows"].as_array().unwrap().len(), 1);
        assert_eq!(report["rows"][0]["value"], expected);
    }
}
