use super::*;
use std::cell::RefCell;

fn record(id: u32, ty: u32, body: &[u8]) -> Vec<u8> {
    record_instance(id, 0, ty, body)
}

fn record_instance(id: u32, instance: u32, ty: u32, body: &[u8]) -> Vec<u8> {
    let mut bytes: Vec<u8> = [id, instance, ty, body.len() as u32, 1, 0]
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
    replay_with_diagnostics(region, requested, payload, bad, &Value::Null)
}

fn replay_with_diagnostics(
    region: u32,
    requested: Option<u64>,
    payload: &[u8],
    bad: bool,
    diagnostics: &Value,
) -> Result<Value, String> {
    let entries = vec![
        json!({"sdoId":0xE402,"label":"正向残余","unit":"N*m","value":999}),
        json!({"sdoId":0x1102,"label":"电阻","unit":"Ω","value":-1}),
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
    rx.try_recv().unwrap()?.view(&entries, diagnostics)
}

#[test]
fn reads_paged_snapshots_without_substituting_live_sdo_values() {
    let mut calibration = record(0xE402, 1, &(-0.375f32).to_le_bytes());
    calibration.extend(record(0xE001, 1, &31f32.to_le_bytes()));
    calibration.extend(record(0xE101, 1, &(-1f32).to_le_bytes()));
    calibration.extend(record(0xE102, 1, &(-1f32).to_le_bytes()));
    calibration.extend(record(0xE103, 1, &1f32.to_le_bytes()));
    let report = replay(1, None, &calibration, false).unwrap();
    assert_eq!(report["invalid"], 1);
    assert_eq!(report["versions"].as_array().unwrap().len(), 2);
    assert_eq!(report["sequence"], "9007199254741001");
    assert_eq!(report["rows"][0]["label"], "校准状态");
    assert_eq!(report["rows"][0]["value"], "0x001F");
    assert_eq!(report["rows"][1]["label"], "电角度零位");
    assert_eq!(report["rows"][1]["value"], "-1");
    assert_eq!(report["rows"][2]["label"], "电机轴编码器方向");
    assert_eq!(report["rows"][2]["value"], "反向 (-1)");
    assert_eq!(report["rows"][3]["label"], "输出轴编码器方向");
    assert_eq!(report["rows"][3]["value"], "正向 (+1)");
    assert_eq!(report["rows"][4]["index"], "0xE402");
    assert_eq!(report["rows"][4]["label"], "正向残余");
    assert_eq!(report["rows"][4]["value"], "-0.375");
    assert_eq!(report["rows"][4]["unit"], "N·m");
    let mut params = record(0x1102, 1, &2.25f32.to_le_bytes());
    let mut curve = Vec::new();
    curve.extend_from_slice(&2u32.to_le_bytes());
    curve.extend_from_slice(&5.0f32.to_le_bytes());
    curve.extend_from_slice(&60.0f32.to_le_bytes());
    curve.extend_from_slice(&20.0f32.to_le_bytes());
    curve.extend_from_slice(&2.0f32.to_le_bytes());
    params.extend(record(0x1601, 6, &curve));
    let report = replay(0, Some(7), &params, false).unwrap();
    assert_eq!(report["sequence"], "7");
    assert_eq!(report["rows"][0]["value"], "2.25");
    assert_eq!(report["rows"][0]["label"], "电阻");
    assert_eq!(report["rows"][1]["index"], "0x1601");
    assert_eq!(report["rows"][1]["label"], "堵转数据");
    assert_eq!(report["rows"][1]["value"], "2 组数据点 (5~20 A · 60~2 s)");
}

fn fault_event_bytes(uptime_us: u64, slot: u16, kind: u8) -> [u8; 12] {
    let mut bytes = [0u8; 12];
    bytes[..8].copy_from_slice(&uptime_us.to_le_bytes());
    bytes[8..10].copy_from_slice(&slot.to_le_bytes());
    bytes[10] = kind;
    bytes
}

#[test]
fn device_log_preserves_counters_and_decodes_events() {
    let mut log = record(0xF301, 4, &u64::MAX.to_le_bytes());
    log.extend(record(0xF302, 4, &668_238_604u64.to_le_bytes()));
    log.extend(record(0xF303, 4, &51_714_970u64.to_le_bytes()));
    log.extend(record(0xF103, 3, &2u32.to_le_bytes()));
    log.extend(record(0xF101, 3, &5u32.to_le_bytes()));
    log.extend(record(0xF201, 7, &fault_event_bytes(52_000, 0, 0)));
    log.extend(record(0xF202, 7, &fault_event_bytes(53_000, 1, 1)));
    log.extend(record(0xF203, 7, &fault_event_bytes(250_000, 0x0603, 2)));
    log.extend(record(0xF204, 3, &5u32.to_le_bytes()));
    let report = replay(2, None, &log, false).unwrap();
    assert_eq!(report["rows"].as_array().unwrap().len(), 9);
    assert_eq!(report["rows"][0]["key"], "0xF101");
    assert_eq!(report["rows"][0]["value"], "故障或警告变化 (5)");
    assert_eq!(report["rows"][1]["key"], "0xF103");
    assert_eq!(report["rows"][1]["label"], "异常掉电次数");
    assert_eq!(report["rows"][1]["value"], "2");
    assert_eq!(report["rows"][2]["key"], "0xF201");
    assert_eq!(report["rows"][2]["label"], "错误 #1");
    assert_eq!(report["rows"][2]["value"], "0.052 s · 电流 · 电机缺相");
    assert_eq!(report["rows"][3]["key"], "0xF202");
    assert_eq!(report["rows"][3]["label"], "警告 #2");
    assert_eq!(report["rows"][3]["value"], "0.053 s · 温度 · 电机过温");
    assert_eq!(report["rows"][4]["key"], "0xF203");
    assert_eq!(report["rows"][4]["label"], "操作失败 #3");
    assert_eq!(
        report["rows"][4]["value"],
        "0.25 s · 0x0603 · 摩擦与齿槽辨识 · 电流或速度超过辨识限制"
    );
    assert_eq!(report["rows"][5]["key"], "0xF204");
    assert_eq!(report["rows"][5]["label"], "力矩故障原因");
    assert_eq!(
        report["rows"][5]["value"],
        "力矩采样缺失 · 采样周期异常 (0x0005)"
    );
    assert_eq!(report["rows"][6]["key"], "0xF301");
    assert_eq!(report["rows"][6]["label"], "本次运行时长");
    assert_eq!(report["rows"][6]["value"], "18446744073709.551615");
    assert_eq!(report["rows"][6]["unit"], "s");
    assert_eq!(report["rows"][7]["key"], "0xF302");
    assert_eq!(report["rows"][7]["value"], "668.238604");
    assert_eq!(report["rows"][7]["unit"], "s");
    assert_eq!(report["rows"][8]["key"], "0xF303");
    assert_eq!(report["rows"][8]["value"], "51.71497");
    assert_eq!(report["rows"][8]["unit"], "s");

    let custom_diag = json!({
        "faults": [
            {"word": 0, "bitIndex": 0, "bit": 1, "slot": 0, "id": "custom_a", "title": "自定义A"},
            {"word": 0, "bitIndex": 4, "bit": 16, "slot": 4, "id": "custom_b", "title": "自定义B", "category": "测试", "code": 0x8123}
        ]
    });
    let mut custom_log = record(0xF201, 7, &fault_event_bytes(10_000, 0, 0));
    custom_log.extend(record(0xF202, 7, &fault_event_bytes(20_000, 0x8123, 2)));
    let custom_report = replay_with_diagnostics(2, None, &custom_log, false, &custom_diag).unwrap();
    assert_eq!(custom_report["rows"][0]["value"], "0.01 s · 自定义A");
    assert_eq!(
        custom_report["rows"][1]["value"],
        "0.02 s · 0x8123 · 测试 · 自定义B"
    );
}

#[test]
fn expired_corrupt_and_overwritten_snapshots_do_not_poison_the_live_cache() {
    let payload = record(0xE101, 1, &1f32.to_le_bytes());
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
    assert!(records::decode(&payload.repeat(2), &[], &Value::Null).is_err());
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
fn ordered_fault_events_decode_chronologically_with_timestamps() {
    let diag = json!({
        "faults": [
            {"word": 1, "bitIndex": 0, "bit": 1, "slot": 32, "category": "硬件", "title": "相电流零偏异常"},
            {"word": 1, "bitIndex": 4, "bit": 16, "slot": 36, "category": "温度", "title": "驱动板过温"}
        ]
    });
    let mut log = record(0xF201, 7, &fault_event_bytes(52_000, 32, 0));
    log.extend(record(0xF202, 7, &fault_event_bytes(120_000, 36, 1)));
    log.extend(record(0xF203, 7, &fault_event_bytes(250_000, 0x0603, 2)));
    log.extend(record(0xF204, 7, &fault_event_bytes(300_000, 0x5555, 2)));
    let report = replay_with_diagnostics(2, None, &log, false, &diag).unwrap();
    let rows = report["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0]["key"], "0xF201");
    assert_eq!(rows[0]["label"], "错误 #1");
    assert_eq!(rows[0]["value"], "0.052 s · 硬件 · 相电流零偏异常");
    assert_eq!(rows[1]["key"], "0xF202");
    assert_eq!(rows[1]["label"], "警告 #2");
    assert_eq!(rows[1]["value"], "0.12 s · 温度 · 驱动板过温");
    assert_eq!(rows[2]["key"], "0xF203");
    assert_eq!(rows[2]["label"], "操作失败 #3");
    assert_eq!(
        rows[2]["value"],
        "0.25 s · 0x0603 · 摩擦与齿槽辨识 · 电流或速度超过辨识限制"
    );
    assert_eq!(rows[3]["key"], "0xF204");
    assert_eq!(rows[3]["label"], "操作失败 #4");
    assert_eq!(rows[3]["value"], "0.3 s · 0x5555");
}
